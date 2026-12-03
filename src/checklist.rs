use crate::input::Instance;
use crate::report::{Group, Version, Writer, default_label, instance, preview};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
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
        low: Option<&Version>,
        high: &Version,
        data: Option<&Instance>,
    ) -> Self {
        let mut names = BTreeSet::new();
        if let Some(data) = data {
            names.extend(data.rows.keys().map(String::as_str));
        }
        if let Some(low) = low {
            for &(name, before) in low.defaults {
                if let (Some(a), Some(Some(b))) = (before, instance::lookup(high.defaults, name))
                    && a != b
                {
                    names.insert(name);
                }
            }
        }
        let mut checks = Vec::new();
        for name in names {
            let target = instance::lookup(high.defaults, name);
            let fields = data.and_then(|d| d.rows.get(name).map(|row| (d, row)));
            let run = fields.and_then(|(d, r)| d.value(r, "PARA_VALUE"));
            let file = fields.and_then(|(d, r)| d.value(r, "FILE_VALUE"));
            let finding = instance::Finding::new(run, file, target);
            if finding.priority == instance::Priority::Aligned {
                continue;
            }
            let reason = if fields.is_some() {
                finding.reason
            } else if data.is_some() {
                "默认值变化，实例未导出此参数".into()
            } else {
                "默认值变化，实例影响待确认".into()
            };
            let guidance = match finding.priority {
                instance::Priority::FileDiffers => {
                    "确认运行值与文件值不同的原因，记录升级后期望的运行值。"
                }
                _ if fields.is_none() || run.is_none() || file.is_none() => {
                    "补采源实例运行值、文件值，确认期望运行值。"
                }
                _ if target.flatten().is_none() => {
                    "核对目标构建的参数说明和清单，确认该参数的适用性。"
                }
                _ => "确认保留实例值或采用目标默认值，记录期望运行值。",
            };
            let hint = business_check(source, high.number, name);
            let action = match hint {
                Some(hint) => format!("{guidance}{hint}"),
                None => guidance.to_owned(),
            };
            checks.push((
                finding.priority,
                Check {
                    name: name.into(),
                    reason,
                    action,
                    source_run: run.map(str::to_owned),
                    source_file: file.map(str::to_owned),
                    target_default: target.flatten().map(str::to_owned),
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
            target: high.number.into(),
            checks: checks.into_iter().map(|(_, c)| c).collect(),
        }
    }

    pub fn show(&self, out: &mut impl Writer, has_instance: bool) -> String {
        let mut summary = format!("升级待办 {} 项。", self.checks.len());
        if !has_instance {
            let collect = format!(
                "实例影响待确认。源库采集命令：{COLLECT}。复查命令：dm-database-upgrade-remind compare --from before.dmbundle --to '{}'",
                self.target
            );
            out.notice(&collect);
            write!(summary, "\n{collect}").unwrap();
        }
        if self.checks.is_empty() {
            out.notice("本次参数对照未发现待办。");
            return summary;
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

    pub fn template(&self) -> Result<String, String> {
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        Ok(format!(
            "# 填写 expected_run（字符串）；留空表示待确认。business_result 可填 待验证、通过、失败、未要求，business_note 记录业务用例及结果。\n{text}"
        ))
    }

    pub fn verify(&self, build: &str, data: &Instance) -> Result<(String, bool), String> {
        if self.format != 1 {
            return Err("无法识别的验收清单格式版本".into());
        }
        if crate::releases::parse(&self.target)? != crate::releases::parse(build)? {
            return Err(format!(
                "目标构建不符，清单要求 {}，实际采集 {}。",
                self.target, build
            ));
        }
        let mut seen = BTreeSet::new();
        let mut report = format!("# 升级后参数验收\n\n目标构建与采集构建一致：{build}\n\n");
        let mut counts = [0usize; 4];
        let mut pending_business = 0;
        if !self.checks.is_empty() {
            report.header([
                "参数名",
                "期望运行值",
                "实际运行值",
                "参数验收",
                "业务验证",
                "业务记录",
            ]);
        }
        for check in &self.checks {
            let name = check.name.trim().to_ascii_uppercase();
            if name.is_empty() || !seen.insert(name.clone()) {
                return Err(format!("清单参数名为空或重复：{name}"));
            }
            let actual = data
                .rows
                .get(&name)
                .and_then(|row| data.value(row, "PARA_VALUE"));
            if check.expect_absent && !check.expected_run.is_empty() {
                return Err(format!("{name} 同时要求参数缺席和具体运行值"));
            }
            let (idx, result) = match actual {
                _ if check.expect_absent && !data.rows.contains_key(&name) => (0, "符合预期"),
                _ if check.expect_absent => (1, "偏离预期"),
                None => (2, "采集缺项"),
                Some(_) if check.expected_run.is_empty() => (3, "预期待确认"),
                Some(value) if value == check.expected_run => (0, "符合预期"),
                Some(_) => (1, "偏离预期"),
            };
            counts[idx] += 1;
            let business = match check.business_result {
                Business::Optional => "未要求",
                Business::Passed => "通过",
                Business::Pending => "待验证",
                Business::Failed => "失败",
            };
            if matches!(check.business_result, Business::Pending | Business::Failed) {
                pending_business += 1;
            }
            report.row([
                name.as_str(),
                if check.expect_absent {
                    "无此参数"
                } else {
                    &check.expected_run
                },
                actual.unwrap_or(if data.rows.contains_key(&name) {
                    "运行值缺失"
                } else {
                    "无此参数"
                }),
                result,
                business,
                &check.business_note,
            ]);
        }
        let [ok, diff, missing, undecided] = counts;
        writeln!(report,"\n符合预期 {ok} 项，偏离预期 {diff} 项，采集缺项 {missing} 项，预期待确认 {undecided} 项。业务待验证或失败 {pending_business} 项。").unwrap();
        Ok((report, ok == self.checks.len() && pending_business == 0))
    }
}

fn business_check(source: &str, target: &str, name: &str) -> Option<&'static str> {
    // These checks come from the two bundled distribution notes.
    use crate::catalog::{PACK6, PACK24};
    if !matches!((source, target), (PACK24, PACK6) | (PACK6, PACK24)) {
        return None;
    }
    match name {
        "CAST_DIGIT_MODE" => Some("用整型列与小数常量的比较查询核对结果，并记录演练前后的差异。"),
        "CHAR_CHECK_INTEGRATED" => Some("用业务字符导入样本核对字符完整性检查结果。"),
        _ => None,
    }
}
