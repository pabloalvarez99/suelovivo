//! `DATA.md` against the files of the repository: every file it names exists,
//! and every data file is named in it.

use std::{collections::BTreeSet, fs, path::Path};

/// Directories that hold nothing of ours to account for.
const SKIP: [&str; 3] = [".git", "dist", "web/public/data"];
/// Build and package directories, skipped wherever they are: `crates/terreno`
/// is a workspace of its own and `ci.sh` leaves a `target` inside it.
const SKIP_ANYWHERE: [&str; 2] = ["target", "node_modules"];
/// Extensions of files that carry data wherever they are.
const DATA: [&str; 14] = [
    "tif", "tiff", "xml", "png", "jpg", "webp", "csv", "bin", "nc", "zip", "eof", "tenv3",
    "geojson", "kml",
];
/// Extensions that make a word in `DATA.md` the name of a file of ours.
const NAMED: [&str; 8] = ["rs", "py", "sh", "md", "toml", "ts", "mjs", "json"];

fn files(root: &Path, dir: &Path, into: &mut BTreeSet<String>) {
    for entry in fs::read_dir(dir).expect("readable directory") {
        let path = entry.expect("readable entry").path();
        let name = path.strip_prefix(root).expect("inside the root");
        let name = name.to_str().expect("UTF-8 path").replace('\\', "/");
        let own = path.file_name().expect("a name");
        let built = path.is_dir() && SKIP_ANYWHERE.iter().any(|d| own == *d);
        if built || SKIP.contains(&name.as_str()) {
            continue;
        }
        if path.is_dir() {
            files(root, &path, into);
        } else {
            into.insert(name);
        }
    }
}

fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map_or_else(String::new, |(_, e)| e.to_ascii_lowercase())
}

fn is_data(name: &str) -> bool {
    name.contains("tests/data/") || DATA.contains(&extension(name).as_str())
}

/// The words of the `code spans` and relative links of a document.
fn mentions(doc: &str) -> Vec<&str> {
    let code = doc.split('`').skip(1).step_by(2);
    let links = doc
        .split("](")
        .skip(1)
        .filter_map(|rest| rest.split(')').next());
    code.chain(links).flat_map(str::split_whitespace).collect()
}

/// Whether a word names a file of this repository, and not a web address, a
/// file of the user or a piece of code.
fn names_a_file(word: &str) -> bool {
    if word.contains("://") || word.starts_with('~') || word.contains("::") {
        return false;
    }
    // `host.org/path`
    if word
        .split_once('/')
        .is_some_and(|(host, _)| host.contains('.') && !host.starts_with('.'))
    {
        return false;
    }
    let extension = extension(word);
    let ours = ["crates/", "scripts/", "web/"];
    ours.iter().any(|d| word.starts_with(d))
        || NAMED.contains(&extension.as_str())
        || DATA.contains(&extension.as_str())
}

fn problems(doc: &str, files: &BTreeSet<String>) -> Vec<String> {
    let named: BTreeSet<&str> = mentions(doc)
        .into_iter()
        .filter(|w| names_a_file(w))
        .collect();
    let mut found: Vec<String> = named
        .iter()
        .filter(|&&n| !files.contains(n))
        .map(|n| format!("names a file that is not there: {n}"))
        .collect();
    found.extend(
        files
            .iter()
            .filter(|f| is_data(f) && !named.contains(f.as_str()))
            .map(|f| format!("does not name this data file: {f}")),
    );
    found
}

#[test]
fn data_md_matches_the_repository() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut all = BTreeSet::new();
    files(&root, &root, &mut all);
    let doc = fs::read_to_string(root.join("DATA.md")).expect("DATA.md");
    let found = problems(&doc, &all);
    assert!(found.is_empty(), "DATA.md {}", found.join("\nDATA.md "));
}

#[test]
fn both_kinds_of_mistake_are_caught() {
    let files: BTreeSet<String> = ["a/tests/data/x.tif", "crates/y.rs"]
        .map(String::from)
        .into();
    let good = "`a/tests/data/x.tif` made by [this](crates/y.rs), see `host.org/a.json`.";
    assert_eq!(problems(good, &files), Vec::<String>::new());
    let gone = format!("{good} Also `crates/demo.rs`.");
    assert_eq!(
        problems(&gone, &files),
        ["names a file that is not there: crates/demo.rs"]
    );
    assert_eq!(
        problems("Only `crates/y.rs`.", &files),
        ["does not name this data file: a/tests/data/x.tif"]
    );
}

#[test]
fn what_a_build_leaves_behind_is_not_data_of_ours() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("data-md-walk");
    for name in [
        "target/a.bin",
        "crates/terreno/target/debug/b.bin",
        "web/node_modules/c.png",
        "crates/x/tests/data/d.tif",
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().expect("a folder")).expect("folders");
        fs::write(path, []).expect("a file");
    }
    let mut found = BTreeSet::new();
    files(&root, &root, &mut found);
    assert_eq!(
        found.into_iter().collect::<Vec<_>>(),
        ["crates/x/tests/data/d.tif"]
    );
}
