//! ATS-001 S1 AC 2f (Board decision 2b, ADR 0003 §5): no Community package depends on the
//! Enterprise package, directly or through another package, and no Community source names it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

/// The Community packages and their source roots.
const COMMUNITY: [&str; 4] = ["ats-core", "ats-api", "ats-workers", "ats-diff-oracle"];
const ENTERPRISE: &str = "ats-ee";

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn metadata() -> Value {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let output = Command::new(cargo)
        .current_dir(workspace_root())
        .args([
            "metadata",
            "--format-version",
            "1",
            "--all-features",
            "--locked",
        ])
        .output()
        .expect("run cargo metadata");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("metadata is JSON")
}

#[test]
fn no_community_package_depends_on_the_enterprise_package() {
    let metadata = metadata();
    let packages = metadata["packages"].as_array().unwrap();
    let name_of: BTreeMap<&str, &str> = packages
        .iter()
        .map(|p| (p["id"].as_str().unwrap(), p["name"].as_str().unwrap()))
        .collect();

    // Declared dependencies of every kind (normal, dev, build), optional or not.
    for package in packages {
        let name = package["name"].as_str().unwrap();
        if !COMMUNITY.contains(&name) {
            continue;
        }
        for dependency in package["dependencies"].as_array().unwrap() {
            assert_ne!(
                dependency["name"].as_str(),
                Some(ENTERPRISE),
                "{name} declares a dependency on {ENTERPRISE}"
            );
        }
    }

    // The resolved graph with every feature on: no path from a Community package reaches it.
    let graph: BTreeMap<&str, Vec<&str>> = metadata["resolve"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|node| {
            let deps = node["deps"]
                .as_array()
                .unwrap()
                .iter()
                .map(|dep| dep["pkg"].as_str().unwrap())
                .collect();
            (node["id"].as_str().unwrap(), deps)
        })
        .collect();
    let mut checked = 0;
    for (id, name) in &name_of {
        if !COMMUNITY.contains(name) || !graph.contains_key(id) {
            continue;
        }
        checked += 1;
        let mut seen = BTreeSet::new();
        let mut stack = vec![*id];
        while let Some(current) = stack.pop() {
            if !seen.insert(current) {
                continue;
            }
            assert_ne!(
                name_of[current], ENTERPRISE,
                "{name} depends on {ENTERPRISE} through its dependency graph"
            );
            stack.extend(graph.get(current).into_iter().flatten().copied());
        }
    }
    assert_eq!(
        checked,
        COMMUNITY.len(),
        "every Community package was checked"
    );
    // The Enterprise package exists and depends on the Community ones, not the reverse.
    assert!(name_of.values().any(|name| *name == ENTERPRISE));
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
}

#[test]
fn no_community_source_names_the_enterprise_crate() {
    // Built at run time so this file does not name it either.
    let needle = ["ats", "ee"].join("_");
    let mut files = Vec::new();
    for package in COMMUNITY {
        files_under(&workspace_root().join("crates").join(package), &mut files);
    }
    assert!(files.len() > 20, "the sources were found: {}", files.len());
    let offenders: Vec<_> = files
        .iter()
        .filter(|path| {
            std::fs::read(path)
                .map(|bytes| String::from_utf8_lossy(&bytes).contains(&needle))
                .unwrap_or(false)
        })
        .collect();
    assert!(offenders.is_empty(), "{offenders:?}");
}
