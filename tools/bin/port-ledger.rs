//! Translation ledger: computes C++ -> Rust coverage and verification metrics
//! from the bundled C++ authored-function snapshot and the Rust module ledger.
//!
//! Usage:
//!   port-ledger                  print the ledger summary
//!   port-ledger --write          regenerate README.md and docs/TRANSLATION_LEDGER.md
//!   port-ledger --check          verify those generated sections are up to date
//!   port-ledger --reference DIR  validate the snapshot against a Cirno-Labs th08 checkout
//!   port-ledger --reference DIR --write-snapshot
//!                                regenerate tools/port-ledger/cxx-authored.csv from the reference

use anyhow::{Context, Result, bail};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const README_START: &str = "<!-- PORT-LEDGER:START -->";
const README_END: &str = "<!-- PORT-LEDGER:END -->";
const DOC_START: &str = "<!-- TRANSLATION-LEDGER:START -->";
const DOC_END: &str = "<!-- TRANSLATION-LEDGER:END -->";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Stat {
    functions: u64,
    bytes: u64,
}

impl Stat {
    fn add(&mut self, other: Stat) {
        self.functions += other.functions;
        self.bytes += other.bytes;
    }
}

#[derive(Clone, Debug)]
struct LedgerRow {
    cxx_module: String,
    rust_targets: Vec<String>,
    status: String,
    notes: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Print,
    Write,
    Check,
}

fn parse_csv(input: &str) -> Result<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' => in_quotes = true,
            ',' => {
                row.push(std::mem::take(&mut field));
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut field));
                if row.iter().all(String::is_empty) {
                    row.clear();
                } else {
                    rows.push(std::mem::take(&mut row));
                }
            }
            '\n' => {
                row.push(std::mem::take(&mut field));
                if row.iter().all(String::is_empty) {
                    row.clear();
                } else {
                    rows.push(std::mem::take(&mut row));
                }
            }
            _ => field.push(ch),
        }
    }
    if in_quotes {
        bail!("unterminated quoted CSV field");
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        if !row.iter().all(String::is_empty) {
            rows.push(row);
        }
    }
    Ok(rows)
}

fn parse_u64(text: &str) -> Result<u64> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Ok(u64::from_str_radix(hex, 16)?)
    } else {
        Ok(text.parse::<u64>()?)
    }
}

fn parse_snapshot(path: &Path) -> Result<BTreeMap<String, Stat>> {
    let raw = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let rows = parse_csv(&raw)?;
    let Some(header) = rows.first() else {
        bail!("{} is empty", path.display());
    };
    let module_col = header.iter().position(|h| h == "module").context("missing module column")?;
    let funcs_col = header.iter().position(|h| h == "functions").context("missing functions column")?;
    let bytes_col = header.iter().position(|h| h == "bytes").context("missing bytes column")?;
    let mut out = BTreeMap::new();
    for (index, row) in rows.iter().enumerate().skip(1) {
        let module = row.get(module_col).with_context(|| format!("row {} missing module", index + 1))?;
        let functions = parse_u64(
            row.get(funcs_col).with_context(|| format!("row {} missing functions", index + 1))?,
        )?;
        let bytes = parse_u64(
            row.get(bytes_col).with_context(|| format!("row {} missing bytes", index + 1))?,
        )?;
        if out.insert(module.clone(), Stat { functions, bytes }).is_some() {
            bail!("duplicate snapshot module {module}");
        }
    }
    Ok(out)
}

fn parse_ledger(path: &Path) -> Result<Vec<LedgerRow>> {
    let raw = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let mut lines = raw.lines();
    let header = lines.next().context("ledger is empty")?;
    if header != "cxx_module\trust_targets\tstatus\tnotes" {
        bail!("unexpected ledger header: {header}");
    }
    let mut rows = Vec::new();
    for (index, line) in lines.enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 4 {
            bail!("ledger line {}: expected 4 tab-separated fields", index + 2);
        }
        let rust_targets = if fields[1] == "-" {
            Vec::new()
        } else {
            fields[1].split(';').map(str::to_owned).collect()
        };
        rows.push(LedgerRow {
            cxx_module: fields[0].to_owned(),
            rust_targets,
            status: fields[2].to_owned(),
            notes: fields[3].to_owned(),
        });
    }
    Ok(rows)
}

fn validate_snapshot(snapshot: &BTreeMap<String, Stat>, ledger: &[LedgerRow]) -> Result<()> {
    let mut seen = BTreeMap::<String, ()>::new();
    for row in ledger {
        if seen.insert(row.cxx_module.clone(), ()).is_some() {
            bail!("duplicate ledger row for {}", row.cxx_module);
        }
        if !matches!(row.status.as_str(), "verified" | "ported" | "partial" | "excluded") {
            bail!("{}: unknown status {}", row.cxx_module, row.status);
        }
        if !snapshot.contains_key(&row.cxx_module) {
            bail!("ledger row {} is not in the C++ snapshot", row.cxx_module);
        }
        if row.status == "excluded" {
            if !row.rust_targets.is_empty() {
                bail!("{} is excluded but has Rust targets", row.cxx_module);
            }
        } else if row.rust_targets.is_empty() {
            bail!("{} has no Rust targets", row.cxx_module);
        }
    }
    for module in snapshot.keys() {
        if !seen.contains_key(module) {
            bail!("C++ unit {module} is missing from the ledger");
        }
    }
    Ok(())
}

fn validate_targets(root: &Path, ledger: &[LedgerRow]) -> Result<()> {
    for row in ledger {
        if row.status == "excluded" {
            continue;
        }
        let mut has_test = false;
        for target in &row.rust_targets {
            let path = root.join(target);
            if !path.is_file() {
                bail!("{}: missing Rust target {}", row.cxx_module, target);
            }
            if fs::read_to_string(&path).is_ok_and(|text| {
                text.contains("#[test]") || text.contains("#[cfg(test)]")
            }) {
                has_test = true;
            }
        }
        if row.status == "verified" && !has_test {
            bail!(
                "{}: status verified requires a Rust test in one of {:?}",
                row.cxx_module,
                row.rust_targets
            );
        }
    }
    Ok(())
}

// Cirno-Labs/th08 is a matching decompilation: every game function in
// `config/symbols.csv` (0x402000..0x475298) is authored and exact. The source is
// split into the original object/translation units listed below. The linker's
// `/ORDER` reconstruction places each object's authored functions and emitted
// inline copies in contiguous address ranges, whose starts are documented in
// the file headers of the Cirno-Labs `src/*.cpp` units. Data-only units have no
// functions and therefore zero functions/bytes in the snapshot.
#[derive(Clone, Copy, Debug)]
struct CirnoUnit {
    file: &'static str,
    start: Option<u64>,
}

const CIRNO_UNITS: &[CirnoUnit] = &[
    CirnoUnit { file: "ascii.cpp", start: Some(0x0040_2000) },
    CirnoUnit { file: "stage.cpp", start: Some(0x0040_71A0) },
    CirnoUnit { file: "bomb.cpp", start: Some(0x0040_BC60) },
    CirnoUnit { file: "bomb_alice.cpp", start: Some(0x0040_D430) },
    CirnoUnit { file: "bomb_marisa.cpp", start: Some(0x0040_E3B0) },
    CirnoUnit { file: "bomb_remilia.cpp", start: Some(0x0040_EE10) },
    CirnoUnit { file: "bomb_sakuya.cpp", start: Some(0x0040_FCD0) },
    CirnoUnit { file: "bomb_yukari.cpp", start: Some(0x0041_0C40) },
    CirnoUnit { file: "bomb_youmu.cpp", start: Some(0x0041_1B10) },
    CirnoUnit { file: "bomb_yuyuko.cpp", start: Some(0x0041_3140) },
    CirnoUnit { file: "spellcard.cpp", start: Some(0x0041_43E0) },
    CirnoUnit { file: "enemyscript.cpp", start: Some(0x0041_8330) },
    CirnoUnit { file: "enemyscriptpattern.cpp", start: Some(0x0042_3390) },
    CirnoUnit { file: "effect.cpp", start: Some(0x0042_5410) },
    CirnoUnit { file: "ending.cpp", start: Some(0x0042_8890) },
    CirnoUnit { file: "enemy.cpp", start: Some(0x0042_9E00) },
    CirnoUnit { file: "bullet.cpp", start: Some(0x0042_F360) },
    CirnoUnit { file: "gui.cpp", start: Some(0x0043_38CA) },
    CirnoUnit { file: "practicebgm.cpp", start: Some(0x0043_9916) },
    CirnoUnit { file: "gamemanager.cpp", start: Some(0x0043_99AC) },
    CirnoUnit { file: "chain.cpp", start: Some(0x0043_C710) },
    CirnoUnit { file: "unsorted.cpp", start: Some(0x0043_D0C0) },
    CirnoUnit { file: "log.cpp", start: Some(0x0043_EA00) },
    CirnoUnit { file: "rng.cpp", start: Some(0x0043_ECC0) },
    CirnoUnit { file: "utils.cpp", start: Some(0x0043_EDB0) },
    CirnoUnit { file: "app.cpp", start: Some(0x0043_EE90) },
    CirnoUnit { file: "unsorted43efef.cpp", start: Some(0x0043_EFEF) },
    CirnoUnit { file: "textsurface.cpp", start: Some(0x0043_F980) },
    CirnoUnit { file: "item.cpp", start: Some(0x0044_0010) },
    CirnoUnit { file: "unsorted4418c0.cpp", start: Some(0x0044_18C0) },
    CirnoUnit { file: "mididevice.cpp", start: Some(0x0044_3C60) },
    CirnoUnit { file: "mmtimer.cpp", start: Some(0x0044_3DF0) },
    CirnoUnit { file: "midi.cpp", start: Some(0x0044_3F30) },
    CirnoUnit { file: "unsorted445453.cpp", start: Some(0x0044_5453) },
    CirnoUnit { file: "musicscreen.cpp", start: Some(0x0044_8A65) },
    CirnoUnit { file: "player.cpp", start: Some(0x0044_9CA0) },
    CirnoUnit { file: "playershot.cpp", start: Some(0x0044_E3A0) },
    CirnoUnit { file: "replay.cpp", start: Some(0x0045_1D90) },
    CirnoUnit { file: "resultscreen.cpp", start: Some(0x0045_3CD1) },
    CirnoUnit { file: "scoredat.cpp", start: Some(0x0045_A500) },
    CirnoUnit { file: "screeneffect.cpp", start: Some(0x0045_B000) },
    CirnoUnit { file: "sound.cpp", start: Some(0x0045_C190) },
    CirnoUnit { file: "spriteengine.cpp", start: Some(0x0045_E430) },
    CirnoUnit { file: "spritedraw.cpp", start: Some(0x0046_2790) },
    CirnoUnit { file: "mainmenu.cpp", start: Some(0x0046_7399) },
    CirnoUnit { file: "dsutil.cpp", start: Some(0x0047_16E0) },
    CirnoUnit { file: "file.cpp", start: Some(0x0047_36C0) },
    CirnoUnit { file: "lzss.cpp", start: Some(0x0047_3CB0) },
    CirnoUnit { file: "archive.cpp", start: Some(0x0047_4860) },
    CirnoUnit { file: "filemodes.cpp", start: None },
    CirnoUnit { file: "unsorted18d7f68.cpp", start: None },
];

const GAME_CODE_START: u64 = 0x0040_2000;
const GAME_CODE_END: u64 = 0x0047_5298;

fn module_for_address(address: u64) -> Result<&'static str> {
    let mut current = None;
    for unit in CIRNO_UNITS {
        if let Some(start) = unit.start
            && start <= address
        {
            current = Some((start, unit.file));
        }
    }
    match current {
        Some((_, file)) if (GAME_CODE_START..GAME_CODE_END).contains(&address) => Ok(file),
        _ => bail!("no Cirno-Labs unit owns function address {address:#x}"),
    }
}

fn derive_reference_stats(root: &Path) -> Result<BTreeMap<String, Stat>> {
    let src_dir = root.join("src");
    let mut cpp_files = Vec::new();
    for entry in fs::read_dir(&src_dir).with_context(|| format!("read {}", src_dir.display()))? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "cpp")
            && let Some(name) = path.file_name().and_then(|name| name.to_str())
        {
            cpp_files.push(name.to_owned());
        }
    }
    let mut expected: Vec<String> = CIRNO_UNITS.iter().map(|unit| unit.file.to_owned()).collect();
    expected.sort();
    cpp_files.sort();
    if cpp_files != expected {
        bail!(
            "Cirno-Labs source layout differs: expected {} .cpp units, found {}",
            expected.len(),
            cpp_files.len()
        );
    }
    for pair in CIRNO_UNITS.windows(2) {
        if let (Some(a), Some(b)) = (pair[0].start, pair[1].start)
            && a >= b
        {
            bail!(
                "Cirno-Labs unit address starts are not ordered: {} vs {}",
                pair[0].file,
                pair[1].file
            );
        }
    }

    let symbols_path = root.join("config/symbols.csv");
    let raw = fs::read_to_string(&symbols_path)
        .with_context(|| format!("read {}", symbols_path.display()))?;
    let rows = parse_csv(&raw)?;
    let header = rows.first().context("symbols.csv is empty")?;
    let header_col = |name: &str| {
        header
            .iter()
            .position(|col| col == name)
            .with_context(|| format!("symbols.csv missing {name} column"))
    };
    let address_col = header_col("address")?;
    let size_col = header_col("size")?;

    let mut computed: BTreeMap<String, Stat> =
        CIRNO_UNITS.iter().map(|unit| (unit.file.to_owned(), Stat::default())).collect();
    for (index, row) in rows.iter().enumerate().skip(1) {
        let address = parse_u64(
            row.get(address_col)
                .with_context(|| format!("symbols.csv row {} missing address", index + 1))?,
        )?;
        if !(GAME_CODE_START..GAME_CODE_END).contains(&address) {
            continue;
        }
        let size_text = row
            .get(size_col)
            .with_context(|| format!("symbols.csv row {} missing size", index + 1))?;
        if size_text.trim().is_empty() {
            bail!("symbols.csv function at {address:#x} has no size");
        }
        let size = parse_u64(size_text)?;
        let module = module_for_address(address)?;
        let stat = computed
            .get_mut(module)
            .with_context(|| format!("no Cirno-Labs snapshot row for {module}"))?;
        stat.functions += 1;
        stat.bytes += size;
    }
    Ok(computed)
}

fn write_snapshot_file(path: &Path, snapshot: &BTreeMap<String, Stat>) -> Result<()> {
    let mut out = String::from("module,functions,bytes\n");
    for unit in CIRNO_UNITS {
        let stat = snapshot.get(unit.file).copied().unwrap_or_default();
        out.push_str(&format!("{},{},{}\n", unit.file, stat.functions, stat.bytes));
    }
    fs::write(path, out).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

fn validate_reference(root: &Path, snapshot: &BTreeMap<String, Stat>) -> Result<()> {
    let computed = derive_reference_stats(root)?;
    if &computed != snapshot {
        let keys: Vec<&String> = computed
            .keys()
            .chain(snapshot.keys())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .filter(|key| computed.get(*key) != snapshot.get(*key))
            .collect();
        bail!(
            "bundled C++ snapshot differs from reference for modules: {}",
            keys.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
        );
    }
    Ok(())
}

fn percent(part: u64, total: u64) -> String {
    if total == 0 {
        return "0.00%".to_owned();
    }
    let pct = part as f64 * 100.0 / total as f64;
    format!("{pct:.2}%")
}

fn count_cell(stat: Stat, total: Stat) -> String {
    format!(
        "{} / {} ({})",
        stat.functions,
        total.functions,
        percent(stat.functions, total.functions)
    )
}

fn byte_cell(stat: Stat, total: Stat) -> String {
    format!(
        "{} / {} ({})",
        format_u64(stat.bytes),
        format_u64(total.bytes),
        percent(stat.bytes, total.bytes)
    )
}

struct Totals {
    reference: Stat,
    verified: Stat,
    ported: Stat,
    partial: Stat,
    excluded: Stat,
    implemented: Stat,
}

fn compute_totals(snapshot: &BTreeMap<String, Stat>, ledger: &[LedgerRow]) -> Totals {
    let mut totals = Totals {
        reference: Stat::default(),
        verified: Stat::default(),
        ported: Stat::default(),
        partial: Stat::default(),
        excluded: Stat::default(),
        implemented: Stat::default(),
    };
    for row in ledger {
        let stat = snapshot.get(&row.cxx_module).copied().unwrap_or_default();
        totals.reference.add(stat);
        match row.status.as_str() {
            "verified" => {
                totals.verified.add(stat);
                totals.implemented.add(stat);
            }
            "ported" => {
                totals.ported.add(stat);
                totals.implemented.add(stat);
            }
            "partial" => {
                totals.partial.add(stat);
                totals.implemented.add(stat);
            }
            "excluded" => totals.excluded.add(stat),
            _ => {}
        }
    }
    totals
}

fn format_u64(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

// Summary rows are shown only for non-empty categories: a zero-function
// category would otherwise print `0 / N (0.00%)`, which looks like a deficit
// even when it just means there is no work in that bucket.
fn append_summary_row(out: &mut String, label: &str, stat: Stat, total: Stat) {
    if stat.functions == 0 {
        return;
    }
    out.push_str(&format!(
        "| {label} | {} | {} |\n",
        count_cell(stat, total),
        byte_cell(stat, total)
    ));
}

fn render_summary(totals: &Totals) -> String {
    let mut out = String::from(
        "| Measure | Functions | Authored C++ bytes |\n| :--- | ---: | ---: |\n",
    );
    append_summary_row(
        &mut out,
        "C++ reference authored functions exact",
        totals.reference,
        totals.reference,
    );
    append_summary_row(
        &mut out,
        "Rust implementation present (verified + ported + partial)",
        totals.implemented,
        totals.reference,
    );
    append_summary_row(
        &mut out,
        "Rust verified by module tests",
        totals.verified,
        totals.reference,
    );
    append_summary_row(
        &mut out,
        "Rust ported (not unit-verified per module)",
        totals.ported,
        totals.reference,
    );
    append_summary_row(
        &mut out,
        "Rust partial / approximate",
        totals.partial,
        totals.reference,
    );
    append_summary_row(
        &mut out,
        "Excluded (debug-only C++ code)",
        totals.excluded,
        totals.reference,
    );
    out
}

fn render_readme(totals: &Totals) -> String {
    render_summary(totals)
}

fn render_docs(
    snapshot: &BTreeMap<String, Stat>,
    ledger: &[LedgerRow],
    totals: &Totals,
) -> String {
    let summary = render_summary(totals);
    let mut rows: Vec<&LedgerRow> = ledger.iter().collect();
    rows.sort_by(|a, b| {
        let sa = snapshot.get(&a.cxx_module).copied().unwrap_or_default();
        let sb = snapshot.get(&b.cxx_module).copied().unwrap_or_default();
        sb.bytes.cmp(&sa.bytes).then_with(|| a.cxx_module.cmp(&b.cxx_module))
    });
    let mut table = String::from(
        "| C++ unit | Rust target(s) | Status | Functions | Bytes | Notes |\n| :--- | :--- | :--- | ---: | ---: | :--- |\n",
    );
    for row in rows {
        let stat = snapshot.get(&row.cxx_module).copied().unwrap_or_default();
        let targets = if row.rust_targets.is_empty() {
            "—".to_owned()
        } else {
            row.rust_targets
                .iter()
                .map(|target| format!("`{target}`"))
                .collect::<Vec<_>>()
                .join("<br>")
        };
        table.push_str(&format!(
            "| `{}` | {} | {} | {} | {} | {} |\n",
            row.cxx_module,
            targets,
            row.status,
            stat.functions,
            format_u64(stat.bytes),
            row.notes
        ));
    }
    format!(
        "> Generated by `cargo run --release --bin port-ledger -- --write`. Do not edit the table manually.\n\n### Summary\n\n{summary}\n### Per-unit ledger\n\n{table}\n"
    )
}

fn replace_block(text: &str, start: &str, end: &str, body: &str) -> Result<String> {
    let start_at = text.find(start).with_context(|| format!("missing marker {start}"))?;
    let body_start = start_at + start.len();
    let end_rel = text[body_start..]
        .find(end)
        .with_context(|| format!("missing marker {end}"))?;
    let body_end = body_start + end_rel;
    Ok(format!(
        "{}{}\n{}{}",
        &text[..body_start],
        if body.ends_with('\n') { "" } else { "\n" },
        body,
        &text[body_end..]
    ))
}

fn find_root(start: &Path) -> Result<PathBuf> {
    let mut dir = start.to_path_buf();
    loop {
        if dir.join("tools/port-ledger/cxx-authored.csv").is_file() {
            return Ok(dir);
        }
        if !dir.pop() {
            bail!("could not locate repository root from {}", start.display());
        }
    }
}

struct Args {
    mode: Mode,
    reference: Option<PathBuf>,
    write_snapshot: bool,
    root: PathBuf,
}

fn parse_args() -> Result<Args> {
    let mut mode = Mode::Print;
    let mut reference = None;
    let mut write_snapshot = false;
    let mut root = None;
    let mut iter = std::env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--write" => {
                if mode == Mode::Check {
                    bail!("--write and --check are mutually exclusive");
                }
                mode = Mode::Write;
            }
            "--check" => {
                if mode == Mode::Write {
                    bail!("--write and --check are mutually exclusive");
                }
                mode = Mode::Check;
            }
            "--reference" => {
                reference = Some(PathBuf::from(iter.next().context("--reference needs a path")?));
            }
            "--write-snapshot" => write_snapshot = true,
            "--root" => {
                root = Some(PathBuf::from(iter.next().context("--root needs a path")?));
            }
            "-h" | "--help" => {
                println!(
                    "Usage: port-ledger [--write|--check] [--reference <th08-cxx-dir>] [--write-snapshot] [--root <repo-dir>]"
                );
                std::process::exit(0);
            }
            other => bail!("unknown argument {other}"),
        }
    }
    if write_snapshot && reference.is_none() {
        bail!("--write-snapshot requires --reference");
    }
    let root = match root {
        Some(root) => root,
        None => find_root(&std::env::current_dir()?)?,
    };
    Ok(Args { mode, reference, write_snapshot, root })
}

fn main() -> Result<()> {
    let Args { mode, reference, write_snapshot, root } = parse_args()?;
    let snapshot_path = root.join("tools/port-ledger/cxx-authored.csv");
    if write_snapshot {
        let reference = reference.as_deref().context("--write-snapshot requires --reference")?;
        let derived = derive_reference_stats(reference)?;
        write_snapshot_file(&snapshot_path, &derived)?;
        println!("updated {}", snapshot_path.display());
    }
    let snapshot = parse_snapshot(&snapshot_path)?;
    let ledger = parse_ledger(&root.join("tools/port-ledger/ledger.tsv"))?;
    validate_snapshot(&snapshot, &ledger)?;
    validate_targets(&root, &ledger)?;
    if let Some(reference) = reference {
        validate_reference(&reference, &snapshot)?;
        println!("C++ reference snapshot matches {}", reference.display());
    }
    let totals = compute_totals(&snapshot, &ledger);
    let readme_block = render_readme(&totals);
    let docs_block = render_docs(&snapshot, &ledger, &totals);

    let readme_path = root.join("README.md");
    let docs_path = root.join("docs/TRANSLATION_LEDGER.md");
    let expected_readme = replace_block(
        &fs::read_to_string(&readme_path)?,
        README_START,
        README_END,
        &readme_block,
    )?;
    let expected_docs = replace_block(
        &fs::read_to_string(&docs_path)?,
        DOC_START,
        DOC_END,
        &docs_block,
    )?;

    match mode {
        Mode::Print => print!("{readme_block}"),
        Mode::Write => {
            fs::write(&readme_path, expected_readme)?;
            fs::write(&docs_path, expected_docs)?;
            println!("updated {}", readme_path.display());
            println!("updated {}", docs_path.display());
        }
        Mode::Check => {
            if fs::read_to_string(&readme_path)? != expected_readme {
                bail!("README.md ledger is stale; run `cargo run --release --bin port-ledger -- --write`");
            }
            if fs::read_to_string(&docs_path)? != expected_docs {
                bail!("docs/TRANSLATION_LEDGER.md is stale; run `cargo run --release --bin port-ledger -- --write`");
            }
            println!("translation ledger is up to date");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_parser_handles_quotes() {
        let rows = parse_csv("a,b\n1,\"x, y\"\n2,\"he said \"\"hi\"\"\"\n").unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1][1], "x, y");
        assert_eq!(rows[2][1], "he said \"hi\"");
    }

    #[test]
    fn percentage_formats_two_decimals() {
        assert_eq!(percent(1, 3), "33.33%");
        assert_eq!(percent(0, 0), "0.00%");
    }

    #[test]
    fn cirno_units_cover_symbol_addresses() {
        assert_eq!(module_for_address(0x0040_2000).unwrap(), "ascii.cpp");
        assert_eq!(module_for_address(0x0045_B000).unwrap(), "screeneffect.cpp");
        assert_eq!(module_for_address(0x0047_5297).unwrap(), "archive.cpp");
        assert!(module_for_address(0x003F_FFFF).is_err());
        assert!(module_for_address(0x0047_5298).is_err());
    }

    #[test]
    fn summary_omits_zero_categories() {
        let totals = Totals {
            reference: Stat { functions: 10, bytes: 100 },
            verified: Stat { functions: 8, bytes: 80 },
            ported: Stat { functions: 2, bytes: 20 },
            partial: Stat::default(),
            excluded: Stat::default(),
            implemented: Stat { functions: 10, bytes: 100 },
        };
        let summary = render_summary(&totals);
        assert!(summary.contains("| C++ reference authored functions exact | 10 / 10 (100.00%) | 100 / 100 (100.00%) |"));
        assert!(summary.contains("| Rust implementation present (verified + ported + partial) | 10 / 10 (100.00%) | 100 / 100 (100.00%) |"));
        assert!(summary.contains("| Rust verified by module tests | 8 / 10 (80.00%) | 80 / 100 (80.00%) |"));
        assert!(summary.contains("| Rust ported (not unit-verified per module) | 2 / 10 (20.00%) | 20 / 100 (20.00%) |"));
        assert!(!summary.contains("Rust partial / approximate"));
        assert!(!summary.contains("Excluded (debug-only C++ code)"));
    }

    #[test]
    fn block_replacement_preserves_markers() {
        let text = "before\n<!-- A -->old<!-- B -->\nafter\n";
        let out = replace_block(text, "<!-- A -->", "<!-- B -->", "new\n").unwrap();
        assert_eq!(out, "before\n<!-- A -->\nnew\n<!-- B -->\nafter\n");
    }
}
