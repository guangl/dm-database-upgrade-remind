use super::{Business, Checklist};
use crate::input::Instance;
use crate::report::Writer;
use std::collections::BTreeSet;
use std::fmt::Write;

impl Checklist {
    pub fn verify(&self, build: &str, data: &Instance) -> Result<(String, bool), String> {
        if self.format != 1 {
            return Err("无法识别的验收清单格式版本".into());
        }
        let target = crate::releases::parse(&self.target)?;
        if target != crate::releases::parse(build)? {
            return Err(format!(
                "目标基线版本不符，清单要求 {}，实际采集 {}。",
                target.number(),
                build
            ));
        }
        let mut seen = BTreeSet::new();
        let mut report = format!("# 升级后参数验收\n\n目标基线版本与采集版本一致：{build}\n\n");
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
            let row = data.rows.get(&name);
            let actual = row.and_then(|row| data.value(row, "PARA_VALUE"));
            if check.expect_absent && !check.expected_run.is_empty() {
                return Err(format!("{name} 同时要求参数缺席和具体运行值"));
            }
            let (idx, result) = match actual {
                _ if check.expect_absent && row.is_none() => (0, "符合预期"),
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
                actual.unwrap_or(if row.is_some() {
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
