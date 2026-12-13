//! Keep unclassified sources in the translator identity, including new files.
//! Only value tables and implementations keyed in emit::by_hash::rules_for
//! belong in this explicit list. The list itself stays in the global key.
use std::{env, fs, path::{Path, PathBuf}};

const PER_PROGRAM: &[&str] = &[
    "emit/bitcode/opt/leaf.rs",
    "emit/bitcode/opt/matrix.rs",
    "emit/bitcode/opt/records.rs",
    "emit/bitcode/opt/reserve.rs",
    "emit/bitcode/opt/retry.rs",
    "emit/bitcode/opt/table_bounds.rs",
    "emit/by_hash/alike.rs",
    "emit/by_hash/batched_lane_reads.rs",
    "emit/by_hash/chosen_samplers.rs",
    "emit/by_hash/code.rs",
    "emit/by_hash/counted_views.rs",
    "emit/by_hash/defrag_scan.rs",
    "emit/by_hash/exchanged_adds.rs",
    "emit/by_hash/half_wave_lds.rs",
    "emit/by_hash/idle_lds_reads.rs",
    "emit/by_hash/no_vignette.rs",
    "emit/by_hash/ordered_views.rs",
    "emit/by_hash/own_barriers.rs",
    "emit/by_hash/profiles.rs",
    "emit/by_hash/rules.rs",
    "emit/by_hash/stripped_gone.rs",
    "emit/by_hash/whole.rs",
    "emit/lower/election.rs",
    "emit/lower/groupable.rs",
    "emit/lower/graphics_words.rs",
    "emit/lower/march.rs",
    "emit/lower/mesh_prefix.rs",
    "emit/sites/table.rs",
];

fn collect(dir: &Path, sources: &mut Vec<String>) {
    for item in fs::read_dir(dir).expect("shader sources") {
        let path = item.expect("source entry").path();
        if path.is_dir() {
            collect(&path, sources);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let name = path.strip_prefix("src").unwrap().to_str().unwrap().replace('\\', "/");
            if !PER_PROGRAM.contains(&name.as_str()) {
                sources.push(format!("src/{name}"));
            }
        }
    }
}

// Only direct children named <name>.pass.rs supply gated callbacks.
// Other Rust sources, including helpers, still belong to the global key.
const SCOPED: &str = "src/emit/bitcode/opt/scoped";

fn scoped_passes(sources: &mut Vec<String>) {
    let mut code = String::new();
    let mut count = 0;
    sources.retain(|path| {
        let file = Path::new(path);
        if file.parent() != Some(Path::new(SCOPED)) || !path.ends_with(".pass.rs") {
            return true;
        }
        let name = file.file_name().unwrap().to_str().unwrap().strip_suffix(".pass.rs").unwrap();
        assert!(!name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'));
        let list = fs::read_to_string(format!("{SCOPED}/{name}.hashes")).expect("missing pass targets");
        let hashes: Vec<u64> = list.lines().map(|line| {
            assert!(line.len() == 16 && line.bytes().all(|b| b.is_ascii_hexdigit()), "bad hash in {name}");
            u64::from_str_radix(line, 16).unwrap()
        }).collect();
        assert!(!hashes.is_empty() && hashes.windows(2).all(|pair| pair[0] < pair[1]), "unsorted or duplicate hashes in {name}");
        let source = format!("concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/\", {path:?})");
        code.push_str(&format!(
            "    Rule {{ name: {name:?}, hashes: &{hashes:?}, pass: include!({source}), text: include_str!({source}), enabled: OnceLock::new() }},\n"
        ));
        count += 1;
        false
    });
    write("scoped.rs", &format!("#[deny(non_local_definitions)]\nstatic RULES: [Rule; {count}] = [\n{code}];\n"));
}

fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    let mut sources = vec!["build.rs".to_owned(), "Cargo.toml".to_owned()];
    collect(Path::new("src"), &mut sources);
    sources.sort_unstable();
    scoped_passes(&mut sources);
    let mut code = String::from("&[\n");
    for path in sources {
        // Use relative paths in the key, independent of the checkout location.
        code.push_str(&format!("    {path:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/\", {path:?})),\n"));
    }
    code.push_str("]\n");
    write("sources.rs", &code);
}

fn write(file: &str, code: &str) {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(file);
    if fs::read_to_string(&out).ok().as_deref() != Some(code) {
        fs::write(out, code).expect("shader cache source list");
    }
}
