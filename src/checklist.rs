mod verify;

use crate::report::comparison::Change;
use crate::report::instance::{InstanceReview, Priority};
use crate::report::{Group, Writer, default_label, preview};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checklist {
    format: u8,
    source: String,
    target: String,
    checks: Vec<Check>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    name: String,
    reason: String,
    action: String,
    source_run: Option<String>,
    source_file: Option<String>,
    target_default: Option<String>,
    expected_run: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    expect_absent: bool,
    business_result: Business,
    #[serde(default)]
    business_note: String,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
enum Business {
    #[serde(rename = "未要求")]
    Optional,
    #[serde(rename = "待验证")]
    Pending,
    #[serde(rename = "通过")]
    Passed,
    #[serde(rename = "失败")]
    Failed,
}

const COLLECT: &str =
    "python3 scripts/collect_defaults.py --instance --host HOST --user USER -o before.dmbundle";

impl Checklist {
    pub fn build(
        source: &str,
        target: &str,
        changed: &[Change<'_>],
        instance: Option<&InstanceReview>,
    ) -> Self {
        // Seed the changed defaults, then attach every exported row. BTreeMap order
        // also breaks ties between checks of equal priority.
        let mut candidates: BTreeMap<_, _> = changed
            .iter()
            .map(|change| (change.name, (Some(change.after), None)))
            .collect();
        if let Some(instance) = instance {
            candidates.extend(
                instance
                    .rows
                    .iter()
                    .map(|(&name, row)| (name, (row.target.value(), Some(row)))),
            );
        }
        let mut checks = Vec::new();
        for (name, (target_default, row)) in candidates {
            let priority = row.map_or(Priority::Incomplete, |r| r.finding.priority);
            if priority == Priority::Aligned {
                continue;
            }
            let run = row.and_then(|r| r.run);
            let file = row.and_then(|r| r.file);
            let reason = match row {
                Some(row) => row.finding.reason.clone(),
                None if instance.is_some() => "默认值变化，实例未导出此参数".into(),
                None => "默认值变化，实例影响待确认".into(),
            };
            let guidance = match priority {
                Priority::FileDiffers => "确认运行值与文件值不同的原因，记录升级后期望的运行值。",
                _ if run.is_none() || file.is_none() => {
                    "补采源实例运行值、文件值，确认期望运行值。"
                }
                _ if target_default.is_none() => {
                    "核对目标构建的参数说明和清单，确认该参数的适用性。"
                }
                _ => "确认保留实例值或采用目标默认值，记录期望运行值。",
            };
            let hint = business_check(source, target, name);
            let action = match hint {
                Some(hint) => format!("{guidance}{hint}"),
                None => guidance.to_owned(),
            };
            checks.push((
                priority,
                Check {
                    name: name.into(),
                    reason,
                    action,
                    source_run: run.map(str::to_owned),
                    source_file: file.map(str::to_owned),
                    target_default: target_default.map(str::to_owned),
                    expected_run: String::new(),
                    expect_absent: false,
                    business_result: if hint.is_some() {
                        Business::Pending
                    } else {
                        Business::Optional
                    },
                    business_note: String::new(),
                },
            ));
        }
        checks.sort_by_key(|(priority, _)| *priority);
        Self {
            format: 1,
            source: source.into(),
            target: target.into(),
            checks: checks.into_iter().map(|(_, c)| c).collect(),
        }
    }

    pub fn show(&self, mut out: Option<&mut impl Writer>, has_instance: bool) -> String {
        let mut summary = format!("升级待办 {} 项。", self.checks.len());
        if !has_instance {
            let collect = format!(
                "实例影响待确认。源库采集命令：{COLLECT}。复查命令：dm-database-upgrade-remind compare --from before.dmbundle --to '{}'",
                self.target
            );
            if let Some(out) = out.as_deref_mut() {
                out.notice(&collect);
            }
            write!(summary, "\n{collect}").unwrap();
        }
        if let Some(out) = out {
            self.write_checks(out);
        }
        for check in self.checks.iter().take(3) {
            write!(
                summary,
                "\n  {}  {}。{}",
                preview(&check.name),
                check.reason,
                check.action
            )
            .unwrap();
        }
        summary
    }

    fn write_checks(&self, out: &mut impl Writer) {
        if self.checks.is_empty() {
            out.notice("本次参数对照未发现待办。");
            return;
        }
        out.section(Group::Tasks, "升级待办", self.checks.len());
        out.header([
            "参数名",
            "触发依据",
            "运行值",
            "文件值",
            "目标默认值",
            "升级前操作",
        ]);
        for check in &self.checks {
            out.row([
                check.name.as_str(),
                &check.reason,
                check.source_run.as_deref().unwrap_or("待核实"),
                check.source_file.as_deref().unwrap_or("待核实"),
                default_label(check.target_default.as_deref()),
                &check.action,
            ]);
        }
        out.end();
        out.notice("升级前可用 --checklist plan.toml 保存待办并填写期望运行值。升级后用 verify --checklist plan.toml --from after.dmbundle 核对实际运行值，业务用例单独记录。");
    }

    pub fn template(&self) -> Result<String, String> {
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        Ok(format!(
            "# 填写 expected_run（字符串）；留空表示待确认。business_result 可填 待验证、通过、失败、未要求，business_note 记录业务用例及结果。\n{text}"
        ))
    }
}

fn business_check(source: &str, target: &str, name: &str) -> Option<&'static str> {
    // These checks come from the two bundled distribution notes.
    use crate::catalog::{BASE_80, BASE_116};
    if !matches!((source, target), (BASE_80, BASE_116) | (BASE_116, BASE_80)) {
        return None;
    }
    match name {
        "CAST_DIGIT_MODE" => Some("用整型列与小数常量的比较查询核对结果，并记录演练前后的差异。"),
        "CHAR_CHECK_INTEGRATED" => Some("用业务字符导入样本核对字符完整性检查结果。"),
        _ => None,
    }
}
