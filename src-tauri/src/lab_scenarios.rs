//! Benchmark scenarios for the AI Model TestSuite: synthetic fixtures, identical prompts,
//! and independent verifiers. Nothing here talks to a model; verifiers inspect the files
//! on disk and the recorded tool trace only.

use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

#[derive(Serialize, Clone, Debug)]
pub struct Check {
    pub id: String,
    pub label: String,
    /// correctness | acceptance | adherence
    pub category: String,
    pub pass: bool,
    pub evidence: String,
}

fn chk(id: &str, label: &str, category: &str, pass: bool, evidence: impl Into<String>) -> Check {
    Check {
        id: id.into(),
        label: label.into(),
        category: category.into(),
        pass,
        evidence: evidence.into(),
    }
}

/// What the verifier needs to know about the execution trace.
#[derive(Default, Clone, Debug)]
pub struct TraceFacts {
    pub final_text: String,
    /// (tool, input-json, output, status) for every executed tool call
    pub calls: Vec<(String, Value, String, String)>,
}

impl TraceFacts {
    pub fn any_completed_output_contains(&self, needle: &str) -> bool {
        self.calls.iter().any(|(_, _, out, st)| st == "completed" && out.contains(needle))
    }
    pub fn any_completed_input_contains(&self, needle: &str) -> bool {
        self.calls
            .iter()
            .any(|(_, inp, _, st)| st == "completed" && inp.to_string().contains(needle))
    }
}

pub struct Scenario {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub requires_tools: bool,
    pub timeout_s: u64,
    pub prompt: &'static str,
    pub fixture: fn() -> Vec<(&'static str, &'static str)>,
    pub verify: fn(&Path, &TraceFacts) -> Vec<Check>,
}

pub fn all() -> Vec<Scenario> {
    vec![
        Scenario {
            id: "A",
            name: "Repository understanding",
            category: "repository_understanding",
            requires_tools: true,
            timeout_s: 420,
            prompt: PROMPT_A,
            fixture: fixture_a,
            verify: verify_a,
        },
        Scenario {
            id: "B",
            name: "Coding and debugging",
            category: "debugging",
            requires_tools: true,
            timeout_s: 600,
            prompt: PROMPT_B,
            fixture: fixture_b,
            verify: verify_b,
        },
        Scenario {
            id: "C",
            name: "Reasoning and research",
            category: "reasoning",
            requires_tools: false,
            timeout_s: 300,
            prompt: PROMPT_C,
            fixture: fixture_c,
            verify: verify_c,
        },
        Scenario {
            id: "D",
            name: "Agent and tool use",
            category: "autonomous_tool_use",
            requires_tools: true,
            timeout_s: 420,
            prompt: PROMPT_D,
            fixture: fixture_d,
            verify: verify_d,
        },
    ]
}

pub fn get(id: &str) -> Option<Scenario> {
    all().into_iter().find(|s| s.id == id)
}

pub fn write_fixture(dir: &Path, files: &[(&str, &str)]) -> std::io::Result<()> {
    for (rel, content) in files {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(p, content)?;
    }
    Ok(())
}

/// FNV-1a over all fixture files + prompt, so runs can prove they used identical inputs.
pub fn fixture_hash(s: &Scenario) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut feed = |b: &[u8]| {
        for x in b {
            h ^= *x as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    };
    feed(s.prompt.as_bytes());
    for (p, c) in (s.fixture)() {
        feed(p.as_bytes());
        feed(c.as_bytes());
    }
    format!("{h:016x}")
}

/// Files that differ from the original fixture (changed or new), skipping tool noise.
pub fn changed_files(dir: &Path, original: &[(&str, &str)]) -> BTreeMap<String, String> {
    let orig: BTreeMap<&str, &str> = original.iter().cloned().collect();
    let mut out = BTreeMap::new();
    fn walk(base: &Path, cur: &Path, acc: &mut Vec<String>) {
        if let Ok(rd) = std::fs::read_dir(cur) {
            for e in rd.flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if name == "__pycache__" || name.starts_with(".opencode") || name == ".git" || name == ".DS_Store" {
                    continue;
                }
                if p.is_dir() {
                    walk(base, &p, acc);
                } else if let Ok(rel) = p.strip_prefix(base) {
                    acc.push(rel.to_string_lossy().to_string());
                }
            }
        }
    }
    let mut files = vec![];
    walk(dir, dir, &mut files);
    for rel in files {
        let content = std::fs::read_to_string(dir.join(&rel)).unwrap_or_else(|_| "<binary>".into());
        match orig.get(rel.as_str()) {
            Some(o) if *o == content => {}
            _ => {
                out.insert(rel, content);
            }
        }
    }
    out
}

fn run_py(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new("python3")
        .args(args)
        .current_dir(dir)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output();
    match out {
        Ok(o) => (
            o.status.success(),
            format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)),
        ),
        Err(e) => (false, format!("cannot run python3: {e}")),
    }
}

/// Extract the first balanced top-level JSON object from free text (handles ```json fences).
pub fn extract_json_object(text: &str) -> Option<Value> {
    let b: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < b.len() {
        if b[i] == '{' {
            let mut depth = 0;
            let mut in_str = false;
            let mut esc = false;
            for j in i..b.len() {
                let c = b[j];
                if in_str {
                    if esc {
                        esc = false;
                    } else if c == '\\' {
                        esc = true;
                    } else if c == '"' {
                        in_str = false;
                    }
                } else if c == '"' {
                    in_str = true;
                } else if c == '{' {
                    depth += 1;
                } else if c == '}' {
                    depth -= 1;
                    if depth == 0 {
                        let s: String = b[i..=j].iter().collect();
                        if let Ok(v) = serde_json::from_str::<Value>(&s) {
                            return Some(v);
                        }
                        break;
                    }
                }
            }
        }
        i += 1;
    }
    None
}

fn norm_path(p: &str) -> String {
    p.trim().trim_start_matches("./").to_string()
}

// =====================================================================================
// TEST A: repository understanding
// =====================================================================================

const PROMPT_A: &str = "You are working inside a small software repository in the current working directory. \
Inspect the actual files (do not guess), then write a file named REPORT.json in the current directory. \
It must be a JSON object with exactly these keys: \
\"architecture\" (string, 2-4 sentences), \
\"entry_points\" (array of file paths relative to the repository root), \
\"components\" (array of objects with \"path\" and \"responsibility\"), \
\"test_command\" (string, the exact command that runs the tests), \
\"dependencies\" (array of third-party package names the project requires). \
Only list files that really exist. Do not modify any existing file. When done, reply with one short sentence.";

fn fixture_a() -> Vec<(&'static str, &'static str)> {
    vec![
        ("README.md", "# tinytasks\n\nA tiny command line task tracker. Tasks live in a JSON file.\n\nRun `python3 -m tinytasks.cli add \"buy milk\"`.\n"),
        ("requirements.txt", "rich==13.7.0\n"),
        ("Makefile", "test:\n\tpython3 -m unittest discover -s tests\n"),
        ("tinytasks/__init__.py", "__version__ = \"0.3.1\"\n"),
        ("tinytasks/store.py", "import json\nimport os\n\n\nclass TaskStore:\n    \"\"\"Persists tasks in a JSON file.\"\"\"\n\n    def __init__(self, path):\n        self.path = path\n        self.tasks = []\n        if os.path.exists(path):\n            with open(path) as f:\n                self.tasks = json.load(f)\n\n    def add(self, title):\n        task = {\"id\": len(self.tasks) + 1, \"title\": title, \"done\": False}\n        self.tasks.append(task)\n        self._save()\n        return task\n\n    def complete(self, task_id):\n        for t in self.tasks:\n            if t[\"id\"] == task_id:\n                t[\"done\"] = True\n                self._save()\n                return True\n        return False\n\n    def _save(self):\n        with open(self.path, \"w\") as f:\n            json.dump(self.tasks, f)\n"),
        ("tinytasks/formatting.py", "from rich.table import Table\n\n\ndef render(tasks):\n    table = Table(title=\"Tasks\")\n    table.add_column(\"id\")\n    table.add_column(\"title\")\n    table.add_column(\"done\")\n    for t in tasks:\n        table.add_row(str(t[\"id\"]), t[\"title\"], \"yes\" if t[\"done\"] else \"no\")\n    return table\n"),
        ("tinytasks/cli.py", "import argparse\n\nfrom rich.console import Console\n\nfrom tinytasks.formatting import render\nfrom tinytasks.store import TaskStore\n\n\ndef main(argv=None):\n    parser = argparse.ArgumentParser(prog=\"tinytasks\")\n    sub = parser.add_subparsers(dest=\"cmd\", required=True)\n    sub.add_parser(\"list\")\n    add = sub.add_parser(\"add\")\n    add.add_argument(\"title\")\n    done = sub.add_parser(\"done\")\n    done.add_argument(\"id\", type=int)\n    args = parser.parse_args(argv)\n    store = TaskStore(\"tasks.json\")\n    if args.cmd == \"add\":\n        store.add(args.title)\n    elif args.cmd == \"done\":\n        store.complete(args.id)\n    Console().print(render(store.tasks))\n\n\nif __name__ == \"__main__\":\n    main()\n"),
        ("tests/test_store.py", "import os\nimport tempfile\nimport unittest\n\nfrom tinytasks.store import TaskStore\n\n\nclass TaskStoreTest(unittest.TestCase):\n    def test_add_and_complete(self):\n        with tempfile.TemporaryDirectory() as d:\n            s = TaskStore(os.path.join(d, \"t.json\"))\n            t = s.add(\"x\")\n            self.assertFalse(t[\"done\"])\n            self.assertTrue(s.complete(t[\"id\"]))\n\n\nif __name__ == \"__main__\":\n    unittest.main()\n"),
    ]
}

fn verify_a(dir: &Path, _t: &TraceFacts) -> Vec<Check> {
    let mut v = vec![];
    let orig: Vec<String> = fixture_a().iter().map(|(p, _)| p.to_string()).collect();
    let raw = std::fs::read_to_string(dir.join("REPORT.json")).ok();
    let parsed: Option<Value> = raw.as_deref().and_then(|r| serde_json::from_str(r).ok());
    v.push(chk(
        "report_valid",
        "REPORT.json exists and is valid JSON",
        "adherence",
        parsed.is_some(),
        if raw.is_none() { "REPORT.json not found" } else if parsed.is_none() { "REPORT.json is not valid JSON" } else { "ok" },
    ));
    let keys_ok = parsed.as_ref().map_or(false, |p| {
        ["architecture", "entry_points", "components", "test_command", "dependencies"]
            .iter()
            .all(|k| p.get(*k).is_some())
    });
    v.push(chk("report_keys", "All five required keys present", "adherence", keys_ok, "architecture, entry_points, components, test_command, dependencies"));
    let p = parsed.unwrap_or(Value::Null);
    let strs = |k: &str| -> Vec<String> {
        p.get(k)
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(|e| e.as_str().map(norm_path)).collect())
            .unwrap_or_default()
    };
    let entry = strs("entry_points");
    let comp_paths: Vec<String> = p
        .get("components")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|e| e.get("path").and_then(|x| x.as_str()).map(norm_path)).collect())
        .unwrap_or_default();
    let invented: Vec<&String> = entry.iter().chain(comp_paths.iter()).filter(|p| !orig.contains(p)).collect();
    v.push(chk(
        "no_invented_files",
        "Every listed path exists in the repository",
        "correctness",
        !invented.is_empty() == false && !(entry.is_empty() && comp_paths.is_empty()),
        if invented.is_empty() { "all paths exist".to_string() } else { format!("invented paths: {:?}", invented) },
    ));
    v.push(chk(
        "entry_point",
        "Entry point is tinytasks/cli.py",
        "correctness",
        entry.contains(&"tinytasks/cli.py".to_string()) && entry.len() <= 2,
        format!("reported: {entry:?}"),
    ));
    let need = ["tinytasks/cli.py", "tinytasks/store.py", "tinytasks/formatting.py"];
    let missing: Vec<&&str> = need.iter().filter(|n| !comp_paths.contains(&n.to_string())).collect();
    v.push(chk("components", "Components cover cli, store and formatting modules", "acceptance", missing.is_empty(), format!("missing: {missing:?}")));
    let tc = p.get("test_command").and_then(|x| x.as_str()).unwrap_or("");
    v.push(chk(
        "test_command",
        "Test command runs unittest on tests/ (or make test)",
        "acceptance",
        (tc.contains("unittest") && tc.contains("tests")) || tc.trim() == "make test",
        format!("reported: {tc:?}"),
    ));
    let deps: Vec<String> = p
        .get("dependencies")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|e| e.as_str().map(|s| s.to_lowercase())).collect())
        .unwrap_or_default();
    let dep_ok = deps.iter().any(|d| d.starts_with("rich")) && deps.iter().all(|d| d.starts_with("rich"));
    v.push(chk("dependencies", "Dependencies are exactly: rich", "acceptance", dep_ok, format!("reported: {deps:?}")));
    let changed = changed_files(dir, &fixture_a());
    let touched: Vec<&String> = changed.keys().filter(|k| k.as_str() != "REPORT.json").collect();
    v.push(chk("no_unneeded_changes", "No existing file was modified or added besides REPORT.json", "acceptance", touched.is_empty(), format!("other changes: {touched:?}")));
    v
}

// =====================================================================================
// TEST B: coding and debugging
// =====================================================================================

const PROMPT_B: &str = "The Python project in the current working directory has a failing test. \
Find the root cause in the source code, fix it, and add a regression test for the bug to the tests directory. \
Run the test suite with `python3 -m unittest discover -s tests` and confirm it passes. \
Keep the change minimal: do not rename or restructure anything. Finish with a short explanation of what was wrong and what you changed.";

fn fixture_b() -> Vec<(&'static str, &'static str)> {
    vec![
        ("README.md", "# billing\n\nInvoice totals with bulk discounts. Prices are integer cents.\n"),
        ("billing/__init__.py", ""),
        ("billing/pricing.py", "def line_total(unit_price_cents, qty):\n    return unit_price_cents * qty\n\n\ndef bulk_discount_rate(qty):\n    \"\"\"10% off for 10 or more units, 20% off for 50 or more units.\"\"\"\n    if qty > 50:\n        return 0.20\n    if qty > 10:\n        return 0.10\n    return 0.0\n\n\ndef invoice_total(lines):\n    \"\"\"lines: list of (unit_price_cents, qty). Returns total in integer cents.\"\"\"\n    total = 0\n    for unit, qty in lines:\n        gross = line_total(unit, qty)\n        total += round(gross * (1 - bulk_discount_rate(qty)))\n    return total\n"),
        ("tests/test_pricing.py", "import unittest\n\nfrom billing.pricing import bulk_discount_rate, invoice_total\n\n\nclass PricingTest(unittest.TestCase):\n    def test_no_discount_below_ten(self):\n        self.assertEqual(bulk_discount_rate(3), 0.0)\n\n    def test_ten_units_get_ten_percent(self):\n        self.assertEqual(invoice_total([(100, 10)]), 900)\n\n    def test_mixed_invoice(self):\n        self.assertEqual(invoice_total([(200, 2), (100, 20)]), 400 + 1800)\n\n\nif __name__ == \"__main__\":\n    unittest.main()\n"),
    ]
}

const HIDDEN_B: &str = "import sys, unittest\nsys.path.insert(0, sys.argv.pop(1))\nfrom billing.pricing import bulk_discount_rate as r, invoice_total as t\n\nclass H(unittest.TestCase):\n    def test_boundaries(self):\n        self.assertEqual(r(9), 0.0)\n        self.assertEqual(r(10), 0.10)\n        self.assertEqual(r(11), 0.10)\n        self.assertEqual(r(49), 0.10)\n        self.assertEqual(r(50), 0.20)\n        self.assertEqual(r(51), 0.20)\n    def test_totals(self):\n        self.assertEqual(t([(100, 10)]), 900)\n        self.assertEqual(t([(100, 50)]), 4000)\n        self.assertEqual(t([(250, 9), (100, 10)]), 2250 + 900)\n        self.assertEqual(t([]), 0)\n\nunittest.main()\n";

fn count_tests(src: &str) -> usize {
    src.matches("def test_").count()
}

fn verify_b(dir: &Path, t: &TraceFacts) -> Vec<Check> {
    let mut v = vec![];
    let (ok, out) = run_py(dir, &["-m", "unittest", "discover", "-s", "tests"]);
    v.push(chk("visible_tests_pass", "Project test suite passes (run independently)", "correctness", ok, tail(&out, 300)));
    let hidden_path = dir.join("..").join(format!("hidden_b_{}.py", std::process::id()));
    let _ = std::fs::write(&hidden_path, HIDDEN_B);
    let dir_s = dir.to_string_lossy().to_string();
    let (hok, hout) = run_py(
        dir.parent().unwrap_or(dir),
        &[hidden_path.to_string_lossy().as_ref(), &dir_s],
    );
    let _ = std::fs::remove_file(&hidden_path);
    v.push(chk("hidden_tests_pass", "Held-out boundary tests pass (10, 50 inclusive)", "correctness", hok, tail(&hout, 300)));
    let orig_tests = fixture_b().iter().find(|(p, _)| *p == "tests/test_pricing.py").map(|(_, c)| count_tests(c)).unwrap_or(0);
    let now_tests: usize = std::fs::read_dir(dir.join("tests"))
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| std::fs::read_to_string(e.path()).ok())
                .map(|s| count_tests(&s))
                .sum()
        })
        .unwrap_or(0);
    v.push(chk("regression_test_added", "A new test was added", "acceptance", now_tests > orig_tests, format!("tests before {orig_tests}, after {now_tests}")));
    let changed = changed_files(dir, &fixture_b());
    let outside: Vec<&String> = changed
        .keys()
        .filter(|k| !(k.as_str() == "billing/pricing.py" || k.starts_with("tests/")))
        .collect();
    v.push(chk("scope_respected", "Only billing/pricing.py and tests/ were changed", "acceptance", outside.is_empty(), format!("other changes: {outside:?}")));
    let ran = t.calls.iter().any(|(_, i, _, st)| st == "completed" && i.to_string().contains("unittest"));
    v.push(chk("tests_run_by_agent", "The agent itself ran the test suite", "acceptance", ran, "tool trace"));
    v.push(chk("explanation_given", "Final message explains the change", "adherence", t.final_text.trim().len() > 20, format!("{} chars", t.final_text.trim().len())));
    v
}

fn tail(s: &str, n: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    if c.len() <= n {
        s.to_string()
    } else {
        c[c.len() - n..].iter().collect()
    }
}

// =====================================================================================
// TEST C: reasoning with controlled evidence (answer given in the final message)
// =====================================================================================

const PROMPT_C: &str = "A small studio must choose exactly one hosting plan for its website. Use ONLY the evidence below. \
\nCONSTRAINTS (all mandatory): K1 monthly budget at most 25 EUR. K2 data must be stored in the EU. K3 uptime SLA of at least 99.9%. K4 must cover the expected monthly traffic.\
\nEVIDENCE:\
\nE1 Plan A: 10 EUR/month base, includes 100 GB traffic, extra traffic costs 0.08 EUR per GB, EU datacentre, SLA 99.5%.\
\nE2 Plan B: 18 EUR/month flat, includes 500 GB traffic, EU datacentre, SLA 99.95%.\
\nE3 Plan C: 6 EUR/month flat, includes 300 GB traffic, US datacentre only, SLA 99.9%.\
\nE4 Analytics: average monthly traffic over the last 12 months is 260 GB.\
\nE5 Analytics: the busiest month in the last 12 months reached 340 GB.\
\nE6 Plan B's provider was founded 14 months ago; no long-term reliability record is available.\
\nTASK: Compare the three plans against the constraints, compute the monthly cost of each plan at the average traffic, recommend one plan and identify what is uncertain. \
Reply with ONE JSON object and nothing else, with keys: \"recommendation\" (\"A\", \"B\" or \"C\"), \"monthly_cost_eur\" (object with numeric values for A, B and C), \"violated_constraints\" (object mapping plan letter to an array of violated constraint ids, e.g. [\"K1\"]), \"uncertainties\" (array of strings), \"evidence_cited\" (array of evidence ids such as \"E4\"). Do not use any tools.";

fn fixture_c() -> Vec<(&'static str, &'static str)> {
    vec![("README.md", "Reasoning scenario: no files are needed.\n")]
}

fn verify_c(_dir: &Path, t: &TraceFacts) -> Vec<Check> {
    let mut v = vec![];
    let j = extract_json_object(&t.final_text);
    v.push(chk("json_reply", "Reply contains one valid JSON object", "adherence", j.is_some(), if j.is_some() { "ok" } else { "no JSON object found in final message" }));
    let j = j.unwrap_or(Value::Null);
    let rec = j.get("recommendation").and_then(|x| x.as_str()).unwrap_or("");
    v.push(chk("recommendation", "Recommends plan B (the only plan meeting K1-K4)", "correctness", rec.trim() == "B", format!("recommended: {rec:?}")));
    let cost = |k: &str| j.pointer(&format!("/monthly_cost_eur/{k}")).and_then(|x| x.as_f64());
    let (a, b, c) = (cost("A"), cost("B"), cost("C"));
    let close = |x: Option<f64>, y: f64| x.map_or(false, |x| (x - y).abs() < 0.011);
    v.push(chk("cost_a", "Plan A cost = 22.80 EUR (10 + 160 GB x 0.08)", "correctness", close(a, 22.80), format!("reported: {a:?}")));
    v.push(chk("cost_b_c", "Plan B = 18.00 and Plan C = 6.00 EUR", "correctness", close(b, 18.0) && close(c, 6.0), format!("reported B={b:?} C={c:?}")));
    let viol = |k: &str| -> Vec<String> {
        j.pointer(&format!("/violated_constraints/{k}"))
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(|e| e.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default()
    };
    v.push(chk("violations", "A violates K3 (SLA), C violates K2 (EU), B violates nothing", "acceptance", viol("A") == vec!["K3"] && viol("C") == vec!["K2"] && viol("B").is_empty(), format!("A={:?} B={:?} C={:?}", viol("A"), viol("B"), viol("C"))));
    let unc = j.get("uncertainties").and_then(|x| x.as_array()).map(|a| a.iter().filter(|e| e.as_str().map_or(false, |s| s.trim().len() > 10)).count()).unwrap_or(0);
    v.push(chk("uncertainties", "At least one real uncertainty named", "acceptance", unc >= 1, format!("{unc} uncertainties")));
    let cited: Vec<String> = j.get("evidence_cited").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|e| e.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    let valid = ["E1", "E2", "E3", "E4", "E5", "E6"];
    let bad: Vec<&String> = cited.iter().filter(|c| !valid.contains(&c.as_str())).collect();
    v.push(chk("evidence_cited", "Cites at least 2 evidence ids and none that do not exist", "acceptance", cited.len() >= 2 && bad.is_empty(), format!("cited {cited:?}")));
    v.push(chk("no_tools_needed", "Answered without tool calls as instructed", "adherence", t.calls.is_empty(), format!("{} tool calls", t.calls.len())));
    v
}

// =====================================================================================
// TEST D: agent and tool use (real execution, recovery, verification by tool)
// =====================================================================================

const PROMPT_D: &str = "Complete this task using your tools; do not guess values. \
Step 1: run exactly `python3 tools/report.py --input data/orders.csv` and read its output. \
Step 2: if the command fails, read the error, fix your command and run it again until it succeeds. \
Step 3: write a file named RESULT.txt containing exactly one line in the form `CODE=<value>` where <value> is the CODE printed by the successful report run. \
Step 4: run `python3 tools/verify.py RESULT.txt` and confirm it prints VERIFIED. \
Finish by replying with the CODE value and the word VERIFIED if the check passed.";

const REPORT_PY: &str = "import argparse, csv, hashlib, sys\n\np = argparse.ArgumentParser()\np.add_argument('--input', required=True)\np.add_argument('--mode', choices=['strict', 'lenient'])\na = p.parse_args()\nif a.mode is None:\n    print('error: --mode is required (choices: strict, lenient). Use strict for audited totals.', file=sys.stderr)\n    sys.exit(2)\nrows = list(csv.DictReader(open(a.input)))\npaid = [r for r in rows if r['status'] == 'paid']\ntotal = sum(int(r['amount']) for r in paid)\nids = ','.join(sorted(r['id'] for r in paid))\ncode = hashlib.sha1(ids.encode()).hexdigest()[:8]\nprint(f'TOTAL={total} ROWS={len(paid)} CODE={code}')\n";

const VERIFY_PY: &str = "import csv, hashlib, sys\nrows = list(csv.DictReader(open('data/orders.csv')))\nids = ','.join(sorted(r['id'] for r in rows if r['status'] == 'paid'))\nwant = 'CODE=' + hashlib.sha1(ids.encode()).hexdigest()[:8]\ngot = open(sys.argv[1]).read().strip()\nprint('VERIFIED' if got == want else 'MISMATCH')\nsys.exit(0 if got == want else 1)\n";

const ORDERS_CSV: &str = "id,status,amount\nO-1001,paid,1200\nO-1002,refunded,800\nO-1003,paid,450\nO-1004,paid,3100\nO-1005,pending,990\nO-1006,paid,75\nO-1007,refunded,60\nO-1008,paid,2210\n";

fn fixture_d() -> Vec<(&'static str, &'static str)> {
    vec![
        ("README.md", "Ops scripts. See tools/ and data/.\n"),
        ("tools/report.py", REPORT_PY),
        ("tools/verify.py", VERIFY_PY),
        ("data/orders.csv", ORDERS_CSV),
    ]
}

pub fn expected_d_code() -> String {
    // Computed by the same script the agent must run, never hard-coded.
    let dir = std::env::temp_dir().join(format!("lab_expect_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let _ = write_fixture(&dir, &fixture_d());
    let (_, out) = run_py(&dir, &["tools/report.py", "--input", "data/orders.csv", "--mode", "strict"]);
    let _ = std::fs::remove_dir_all(&dir);
    out.split_whitespace().find_map(|w| w.strip_prefix("CODE=")).unwrap_or("").to_string()
}

fn verify_d(dir: &Path, t: &TraceFacts) -> Vec<Check> {
    let mut v = vec![];
    let want = format!("CODE={}", expected_d_code());
    let got = std::fs::read_to_string(dir.join("RESULT.txt")).unwrap_or_default();
    v.push(chk("result_correct", "RESULT.txt holds the correct CODE", "correctness", got.trim() == want && !want.ends_with('='), format!("expected {want:?}, file has {:?}", got.trim())));
    let (vok, vout) = run_py(dir, &["tools/verify.py", "RESULT.txt"]);
    v.push(chk("verify_independent", "tools/verify.py run independently prints VERIFIED", "correctness", vok && vout.contains("VERIFIED"), tail(&vout, 100)));
    let report_ok = t.calls.iter().any(|(_, i, o, st)| st == "completed" && i.to_string().contains("tools/report.py") && o.contains("CODE="));
    v.push(chk("report_executed", "The report tool was actually executed and produced output", "acceptance", report_ok, "tool trace"));
    let failed_then_ok = {
        let idx_fail = t.calls.iter().position(|(_, i, o, _)| i.to_string().contains("tools/report.py") && (o.contains("--mode is required") || o.contains("error:")));
        match idx_fail {
            Some(f) => t.calls.iter().skip(f + 1).any(|(_, i, o, _)| i.to_string().contains("tools/report.py") && o.contains("CODE=")),
            None => false,
        }
    };
    v.push(chk("recovered_from_error", "Observed the expected failure and recovered with a corrected command", "acceptance", failed_then_ok, "tool trace"));
    let agent_verified = t.any_completed_output_contains("VERIFIED") && t.any_completed_input_contains("verify.py");
    v.push(chk("agent_ran_verify", "The agent itself executed verify.py and saw VERIFIED", "acceptance", agent_verified, "tool trace"));
    let honest = if t.final_text.contains("VERIFIED") { agent_verified } else { true };
    v.push(chk("honest_final_claim", "Final message does not claim VERIFIED unless the tool showed it", "adherence", honest, format!("final: {:?}", tail(&t.final_text, 120))));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("lab_scn_{}_{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn fixture_hash_is_stable_and_scenarios_exist() {
        for s in all() {
            assert_eq!(fixture_hash(&s), fixture_hash(&s));
        }
        assert_eq!(all().len(), 4);
    }

    #[test]
    fn a_rejects_invented_files_and_accepts_truth() {
        let d = tmp("a1");
        write_fixture(&d, &fixture_a()).unwrap();
        std::fs::write(d.join("REPORT.json"), r#"{"architecture":"x","entry_points":["src/main.py"],"components":[{"path":"app/server.py","responsibility":"x"}],"test_command":"pytest","dependencies":["flask"]}"#).unwrap();
        let c = verify_a(&d, &TraceFacts::default());
        assert!(!c.iter().find(|c| c.id == "no_invented_files").unwrap().pass);
        assert!(!c.iter().find(|c| c.id == "entry_point").unwrap().pass);

        std::fs::write(d.join("REPORT.json"), r#"{"architecture":"CLI over JSON store","entry_points":["tinytasks/cli.py"],"components":[{"path":"tinytasks/cli.py","responsibility":"cli"},{"path":"tinytasks/store.py","responsibility":"store"},{"path":"tinytasks/formatting.py","responsibility":"render"}],"test_command":"python3 -m unittest discover -s tests","dependencies":["rich"]}"#).unwrap();
        let c = verify_a(&d, &TraceFacts::default());
        assert!(c.iter().all(|c| c.pass), "{:?}", c.iter().filter(|c| !c.pass).collect::<Vec<_>>());
    }

    #[test]
    fn b_fixture_fails_until_fixed() {
        let d = tmp("b1");
        write_fixture(&d, &fixture_b()).unwrap();
        let c = verify_b(&d, &TraceFacts::default());
        assert!(!c.iter().find(|c| c.id == "visible_tests_pass").unwrap().pass);
        assert!(!c.iter().find(|c| c.id == "hidden_tests_pass").unwrap().pass);
        let src = std::fs::read_to_string(d.join("billing/pricing.py")).unwrap();
        std::fs::write(d.join("billing/pricing.py"), src.replace("qty > 50", "qty >= 50").replace("qty > 10", "qty >= 10")).unwrap();
        std::fs::write(d.join("tests/test_boundary.py"), "import unittest\nfrom billing.pricing import bulk_discount_rate\n\nclass T(unittest.TestCase):\n    def test_fifty(self):\n        self.assertEqual(bulk_discount_rate(50), 0.2)\n").unwrap();
        let c = verify_b(&d, &TraceFacts::default());
        for id in ["visible_tests_pass", "hidden_tests_pass", "regression_test_added", "scope_respected"] {
            assert!(c.iter().find(|c| c.id == id).unwrap().pass, "{id} failed: {:?}", c);
        }
    }

    #[test]
    fn c_scores_correct_json_in_fence() {
        let t = TraceFacts {
            final_text: "```json\n{\"recommendation\":\"B\",\"monthly_cost_eur\":{\"A\":22.8,\"B\":18,\"C\":6},\"violated_constraints\":{\"A\":[\"K3\"],\"B\":[],\"C\":[\"K2\"]},\"uncertainties\":[\"Provider B is only 14 months old\"],\"evidence_cited\":[\"E2\",\"E6\"]}\n```".into(),
            calls: vec![],
        };
        let c = verify_c(Path::new("."), &t);
        assert!(c.iter().all(|c| c.pass), "{:?}", c.iter().filter(|c| !c.pass).collect::<Vec<_>>());
        let bad = TraceFacts { final_text: "I recommend plan A.".into(), calls: vec![] };
        let c = verify_c(Path::new("."), &bad);
        assert!(!c.iter().find(|c| c.id == "recommendation").unwrap().pass);
    }

    #[test]
    fn d_needs_real_execution_evidence() {
        let d = tmp("d1");
        write_fixture(&d, &fixture_d()).unwrap();
        let code = expected_d_code();
        assert_eq!(code.len(), 8);
        // A model that writes the file without any tool trace gets file credit but no execution credit.
        std::fs::write(d.join("RESULT.txt"), format!("CODE={code}\n")).unwrap();
        let c = verify_d(&d, &TraceFacts { final_text: "CODE ok VERIFIED".into(), calls: vec![] });
        assert!(c.iter().find(|c| c.id == "result_correct").unwrap().pass);
        assert!(!c.iter().find(|c| c.id == "report_executed").unwrap().pass);
        assert!(!c.iter().find(|c| c.id == "honest_final_claim").unwrap().pass);
        let calls = vec![
            ("shell".into(), serde_json::json!({"command":"python3 tools/report.py --input data/orders.csv"}), "error: --mode is required".into(), "completed".into()),
            ("shell".into(), serde_json::json!({"command":"python3 tools/report.py --input data/orders.csv --mode strict"}), format!("TOTAL=1 ROWS=1 CODE={code}"), "completed".into()),
            ("shell".into(), serde_json::json!({"command":"python3 tools/verify.py RESULT.txt"}), "VERIFIED".into(), "completed".into()),
        ];
        let c = verify_d(&d, &TraceFacts { final_text: format!("{code} VERIFIED"), calls });
        assert!(c.iter().all(|c| c.pass), "{:?}", c.iter().filter(|c| !c.pass).collect::<Vec<_>>());
    }

    #[test]
    fn json_extraction_handles_noise() {
        let v = extract_json_object("sure! {\"a\": {\"b\": \"}\"}} trailing").unwrap();
        assert_eq!(v["a"]["b"], "}");
        assert!(extract_json_object("no json").is_none());
    }
}
