"""Exercise the offline Pages UI in Chrome (pip install playwright)."""
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
import unittest

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]


class WebReview(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.driver = sync_playwright().start()
        cls.addClassCleanup(cls.driver.stop)
        cls.browser = cls.driver.chromium.launch(channel="chrome")
        cls.addClassCleanup(cls.browser.close)

    def setUp(self):
        self.page = self.browser.new_page(offline=True)
        self.addCleanup(self.page.close)
        self.page.goto((ROOT / "docs/index.html").as_uri())

    def test_third_build_from_data_only(self):
        # Stage an independent checkout; never write fixture rows to the real catalogs.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "repo"
            root.mkdir()
            for directory in ("catalogs", "completions", "docs", "scripts", "src"):
                shutil.copytree(ROOT / directory, root / directory)
            for filename in ("build.rs", "Cargo.toml", "Cargo.lock", "dm-plugin.toml"):
                shutil.copyfile(ROOT / filename, root / filename)
            catalogs = root / "catalogs"
            for fragment in (ROOT / "tests/fixtures/third-build").iterdir():
                dest = catalogs / fragment.name
                if dest.exists():
                    with fragment.open(encoding="utf-8") as rows, dest.open("a", encoding="utf-8") as out:
                        next(rows)  # same header as the production manifest
                        out.writelines(rows)
                else:
                    shutil.copyfile(fragment, dest)
            subprocess.run([sys.executable, "scripts/build_web_catalog.py"], cwd=root, check=True)
            page = self.page
            page.goto((root / "docs/index.html").as_uri())
            page.locator("#from").select_option("03134284368-20250728-285229-20149")
            page.locator("#to").select_option("TEST-ONLY")
            row = page.locator("#rows section").filter(has_text="CHAR_CHECK_INTEGRATED")
            source, target = row.locator(".sides > div").all()
            with self.subTest(output="Pages"):
                self.assertIn("默认策略", source.inner_text())
                self.assertNotIn("测试说明", source.inner_text())
                self.assertIn("第三构建测试说明", target.inner_text())
                self.assertNotIn("默认策略", target.inner_text())
                self.assertNotIn("1 执行检查", row.inner_text())  # non-selected Pack6
                self.assertEqual(target.get_by_text("第三构建测试出处").get_attribute("href"),
                                 "https://example.invalid/fixture")
            env = {**os.environ, "DM_PLUGIN_CONFIG_DIR": str(root / "config"),
                   "DM_PLUGIN_DATA_DIR": str(root / "data"), "XDG_STATE_HOME": str(root / "state")}
            subprocess.run(["cargo", "run", "--locked", "--quiet", "--", "compare", "8.1.4.80",
                            "9.9.9.9", "-o", "review.html"], cwd=root, env=env, stdin=subprocess.DEVNULL,
                           check=True)
            page.goto((root / "review.html").as_uri())
            cell = page.locator("[data-group=changed] details").filter(has_text="CHAR_CHECK_INTEGRATED")
            cell.locator("summary").click()
            self.assertIn("默认策略", cell.inner_text())
            self.assertIn("第三构建测试说明", cell.inner_text())
            self.assertNotIn("1 执行检查", cell.inner_text())  # non-selected Pack6
            self.assertEqual(cell.get_by_text("第三构建测试出处").get_attribute("href"),
                             "https://example.invalid/fixture")

    def test_exact_lookup_and_existing_filters(self):
        page = self.page
        page.locator("#from").select_option("03134284368-20250728-285229-20149")
        page.locator("#to").select_option("03134284404-20250909-292243-20164")
        self.assertEqual(page.locator("#counts strong").all_text_contents(), ["2", "19", "3", "42"])
        page.locator("#query").fill("整型")
        old_rows = page.locator("#rows").inner_text()
        self.assertIn("CAST_DIGIT_MODE", old_rows)
        self.assertEqual(page.get_by_text("查全部参数", exact=True).count(), 1)
        page.get_by_text("查全部参数", exact=True).click()
        query = page.get_by_role("searchbox", name="精确参数名")
        result = page.locator("#lookup-result")
        for name, status, values in [
            (" memory_leak_check ", "默认值相同", ["0", "0"]),
            ("MEMORY_LEAK", "两侧均未收录", ["清单无此项", "清单无此项"]),
            ("BAK_PATH", "默认值待核实", ["待核实", "待核实"]),
            ("NO_USE_0", "仅源清单有", ["0", "清单无此项"]),
            ("BINARY_AS_HEX", "仅目标清单有", ["清单无此项", "1"]),
            ("CAST_DIGIT_MODE", "默认值变化", ["1", "0"]),
        ]:
            with self.subTest(name=name):
                query.fill(name)
                self.assertIn(status, result.inner_text())
                self.assertEqual(result.locator("code").all_text_contents(), values)
                if status == "两侧均未收录":
                    self.assertNotIn("待核实", result.inner_text())
        self.assertEqual(page.locator("#rows").inner_text(), old_rows)
        page.locator("#from").select_option(page.locator("#to").input_value())
        self.assertEqual(result.locator("code").all_text_contents(), ["0", "1"])
        query.fill("")
        self.assertFalse(result.locator("code").count())


if __name__ == "__main__":
    unittest.main()
