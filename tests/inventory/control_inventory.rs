//! The checked-in tables are the inventory. Inspect the real declarations
//! (including private, platform-specific types) without linking a second game.
#![cfg(not(target_arch = "wasm32"))]

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
use syn::visit::Visit;

const ROOT: &str = "spec/controls";
const ACCESS: &[&str] = &["Local", "Read", "Write", "Auto", "Solo", "Host", "Internal"];

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
}

fn rows(file: &str) -> Vec<Vec<String>> {
    let text = fs::read_to_string(repo().join(ROOT).join(file)).unwrap();
    text.lines()
        .filter(|s| s.starts_with("| ") && !s.starts_with("| ---"))
        .map(|s| {
            let row = s
                .strip_prefix('|')
                .unwrap()
                .strip_suffix('|')
                .unwrap_or_else(|| panic!("{file}: unclosed table row {s}"));
            row.split('|').map(|c| c.trim().to_string()).collect()
        })
        .collect()
}

type Families = BTreeMap<(String, String), String>;

fn families() -> Families {
    let mut names = Families::new();
    let mut prefixes = BTreeSet::new();
    for row in rows("sources.md").into_iter().skip(1) {
        let [alias, link] = row.as_slice() else {
            panic!("expected prefix and source in {row:?}")
        };
        let (name, path) = link
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(')'))
            .and_then(|s| s.split_once("](../../"))
            .expect("use a relative Markdown source link");
        assert!(prefixes.insert(alias.clone()), "repeated prefix {alias}");
        assert!(
            names
                .insert((path.to_string(), name.to_string()), alias.clone())
                .is_none(),
            "repeated source {link}"
        );
    }
    names
}

#[derive(Default)]
struct Code {
    required: BTreeSet<String>,
    available: BTreeSet<String>,
    families: Families,
}

// A shortcut, gesture or inspector can bypass the named button components.
// Require a reference to the handler, even if it only updates local state.
#[derive(Default)]
struct InputHandler(bool);

impl<'ast> Visit<'ast> for InputHandler {
    fn visit_path(&mut self, path: &'ast syn::Path) {
        let mut segments = path.segments.iter().rev();
        if segments.next().is_some_and(|s| s.ident == "Pressed")
            && segments.next().is_some_and(|s| s.ident == "Interaction")
        {
            self.0 = true;
        } else if !self.0 {
            syn::visit::visit_path(self, path);
        }
    }

    fn visit_ident(&mut self, ident: &'ast syn::Ident) {
        if !self.0 {
            self.0 = matches!(
                ident.to_string().as_str(),
                "KeyCode" | "MouseButton" | "TouchPhase" | "just_pressed" | "any_just_pressed"
            );
        }
    }
}

impl Code {
    fn handler(&mut self, path: &str, owner: &str, sig: &syn::Signature, body: &syn::Block) {
        let key = format!("[Fn.{owner}{}](../../{path})", sig.ident);
        let mut input = InputHandler::default();
        input.visit_block(body);
        if input.0 {
            self.required.insert(key);
        } else {
            self.available.insert(key);
        }
    }

    fn scan(&mut self, dir: &Path) {
        for entry in fs::read_dir(dir).unwrap() {
            let file = entry.unwrap().path();
            let name = file.file_stem().unwrap().to_str().unwrap();
            if matches!(name, "tests" | "test")
                || name.ends_with("_test")
                || name.ends_with("_tests")
            {
                continue;
            }
            if file.is_dir() {
                self.scan(&file);
                continue;
            }
            if file.extension().is_none_or(|s| s != "rs") {
                continue;
            }
            let path = file
                .strip_prefix(repo())
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let game = !path.starts_with("crates/") || path.starts_with("crates/kwt-company/");
            if !game && !self.families.keys().any(|(p, _)| *p == path) {
                continue;
            }
            let source = fs::read_to_string(&file).unwrap();
            let tree = syn::parse_file(&source).unwrap_or_else(|e| panic!("{path}: {e}"));
            for item in tree.items {
                match item {
                    syn::Item::Enum(item) => {
                        let ty = item.ident.to_string();
                        let key = (path.clone(), ty.clone());
                        if let Some(prefix) = self.families.remove(&key) {
                            for variant in item.variants {
                                self.required.insert(format!("{prefix}.{}", variant.ident));
                            }
                        } else if game
                            && [
                                "Action",
                                "Control",
                                "Command",
                                "Intent",
                                "Choice",
                                "Order",
                                "Request",
                                "Button",
                                "Field",
                                "Operation",
                                "Response",
                                "Gesture",
                            ]
                            .iter()
                            .any(|suffix| ty.ends_with(suffix))
                        {
                            panic!("Classify {ty} in {path} in {ROOT}/sources.md");
                        }
                    }
                    syn::Item::Struct(item) if game => {
                        let key = format!("[Ui.{}](../../{path})", item.ident);
                        if item.ident.to_string().ends_with("Button") {
                            self.required.insert(key);
                        } else {
                            self.available.insert(key);
                        }
                    }
                    syn::Item::Fn(item)
                        if game && !item.attrs.iter().any(|a| a.path().is_ident("test")) =>
                    {
                        self.handler(&path, "", &item.sig, &item.block);
                    }
                    syn::Item::Impl(item) if game => {
                        let syn::Type::Path(ty) = *item.self_ty else {
                            continue;
                        };
                        let owner = format!("{}.", ty.path.segments.last().unwrap().ident);
                        for method in item.items {
                            if let syn::ImplItem::Fn(method) = method {
                                self.handler(&path, &owner, &method.sig, &method.block);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    // The web-only controls have a single click dispatcher. Also match the
    // named launch inputs, protocol tabs and referenced JS functions.
    fn browser(&mut self) {
        let feed = fs::read_to_string(repo().join("assets/js/protocol_feed.js")).unwrap();
        for line in feed.lines().filter_map(|s| s.trim().strip_prefix("case ")) {
            let name = line.split_once(':').unwrap().0.trim_matches(['\'', '"']);
            self.required.insert(format!("Web.{name}"));
        }
        let model = fs::read_to_string(repo().join("assets/js/protocol_model.js")).unwrap();
        let protocols = model
            .split_once("export const protocols = {")
            .unwrap()
            .1
            .split_once("\n};")
            .unwrap()
            .0;
        for (name, _) in protocols
            .lines()
            .filter_map(|line| line.trim().split_once(": {"))
        {
            self.required.insert(format!("Protocol.{name}"));
        }
        let html = fs::read_to_string(repo().join("index.html")).unwrap();
        for element in html.split('<') {
            let tag = element.split('>').next().unwrap();
            let mut attrs = tag.split_whitespace();
            if !matches!(
                attrs.next(),
                Some("button" | "input" | "select" | "textarea")
            ) {
                continue;
            }
            let id = attrs
                .find_map(|attr| attr.strip_prefix("id="))
                .map(|s| s.trim_matches(['\'', '"']))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| panic!("index.html: missing control id on <{tag}>"));
            assert!(
                self.required.insert(format!("Html.{id}")),
                "duplicate control id {id}"
            );
        }
        for (prefix, file) in [
            ("Feed", "protocol_feed"),
            ("Launch", "launch"),
            ("Analysis", "kwwhat_report"),
            ("Opening", "site/opening"),
        ] {
            let source = fs::read_to_string(repo().join(format!("assets/js/{file}.js"))).unwrap();
            for (name, _) in source
                .split("function ")
                .skip(1)
                .filter_map(|s| s.split_once('('))
            {
                self.available.insert(format!("{prefix}.{name}"));
            }
        }
    }
}

fn policies() -> BTreeMap<String, BTreeSet<String>> {
    let mut objects = BTreeMap::new();
    for row in rows("objects.md").into_iter().skip(1) {
        let [name, access, address, guard] = row.as_slice() else {
            panic!("invalid object {row:?}")
        };
        let methods = access
            .split(", ")
            .map(str::to_string)
            .collect::<BTreeSet<_>>();
        assert!(
            methods.iter().all(|m| ACCESS.contains(&m.as_str()))
                && !address.is_empty()
                && !guard.is_empty(),
            "invalid rule for {name}"
        );
        assert!(
            objects.insert(name.clone(), methods).is_none(),
            "duplicate object {name}"
        );
    }
    objects
}

fn valid_status(access: &str, status: &str) -> bool {
    match status {
        "View" => matches!(access, "Local" | "Read"),
        "Local risk" => matches!(access, "Write" | "Auto"),
        "Routed" => matches!(access, "Write" | "Read" | "Auto"),
        "Guarded" => access == "Write",
        "Partial" | "Gap" => matches!(access, "Local" | "Write" | "Read" | "Auto"),
        "Solo" => matches!(access, "Local" | "Auto" | "Solo"),
        "Host" | "Internal" => status == access,
        _ => false,
    }
}

// The release decision is independent of the current implementation. In
// particular a routed purchase can still be deferred, and a gap can block v2.
fn valid_release(access: &str, status: &str, scope: &str, plan: &str) -> bool {
    match (access, status) {
        ("Host" | "Internal", _) => scope == "Required",
        (_, "Solo") => scope == "Solo",
        _ => match scope {
            "Required" => status != "Guarded",
            "Solo" => access != "Write",
            task @ ("NET-008" | "NET-010") => {
                plan.split_once("## Deferred work")
                    .is_some_and(|(_, deferred)| {
                        deferred.lines().any(|line| {
                            line.starts_with(&format!("- [ ] **{task}** · ⚪ Deferred"))
                        })
                    })
            }
            _ => false,
        },
    }
}

// One entry per required control, including aliases grouped on the same
// row. The suite still has to run. A source link only locates the check.
fn evidence() -> BTreeSet<String> {
    let mut controls = BTreeSet::new();
    let table = rows("../HUD_EVIDENCE.md");
    assert_eq!(
        table[0],
        [
            "Catalog",
            "Required controls",
            "Checks and expected results"
        ]
    );
    for row in &table[1..] {
        let [catalog, titles, proof] = row.as_slice() else {
            panic!("invalid evidence row {row:?}")
        };
        let file = catalog
            .split_once("](controls/")
            .and_then(|(_, path)| path.strip_suffix(')'))
            .unwrap_or_else(|| panic!("expected a catalog link in {catalog}"));
        let mut linked = false;
        for destination in proof.split("](").skip(1) {
            let (path, _) = destination.split_once(')').expect("unclosed evidence link");
            let path = path
                .strip_prefix("../")
                .expect("link to a check in this repository");
            assert!(
                repo().join(path).is_file() && !path.contains("..") && !path.starts_with('/'),
                "{file}: missing check {path}"
            );
            linked |= [".rs", ".mjs", ".spec.ts", ".sh"]
                .iter()
                .any(|suffix| path.ends_with(suffix));
        }
        assert!(linked, "{file}: link the checks for {titles}");
        for title in titles.split(" · ") {
            let location = format!("{file} / {title}");
            assert!(
                controls.insert(location.clone()),
                "duplicate evidence for {location}"
            );
        }
    }
    controls
}

#[test]
fn every_control_has_one_reviewed_object_and_access_rule() {
    let plan = fs::read_to_string(repo().join("spec/V2_RELEASE_PLAN.md")).unwrap();
    let mut proofs = evidence();
    let mut code = Code {
        families: families(),
        ..Default::default()
    };
    let family_count = code.families.len();
    for dir in [
        "src",
        "v2/live",
        "crates/kwt-company/src",
        "crates/kwt-server/src",
        "crates/kwt-engine/src",
    ] {
        code.scan(&repo().join(dir));
    }
    code.browser();
    assert!(
        code.families.is_empty(),
        "removed or renamed sources: {:?}",
        code.families
    );
    let required_count = code.required.len();
    let objects = policies();
    let mut seen = BTreeMap::new();
    let mut covered = BTreeSet::new();
    let mut counts = BTreeMap::new();
    let mut writes = BTreeMap::new();
    let mut incomplete = Vec::new();
    let mut scope_counts = BTreeMap::new();
    let index = fs::read_to_string(repo().join(ROOT).join("README.md")).unwrap();
    for entry in fs::read_dir(repo().join(ROOT)).unwrap() {
        let file = entry.unwrap().file_name().to_str().unwrap().to_owned();
        if !file.ends_with(".md")
            || matches!(file.as_str(), "README.md" | "sources.md" | "objects.md")
        {
            continue;
        }
        assert!(
            index.contains(&format!("]({file})")),
            "{file}: link the catalog from {ROOT}/README.md"
        );
        let mut titles = BTreeSet::new();
        let mut header = false;
        for row in rows(&file) {
            if row
                == [
                    "Control",
                    "Object",
                    "Access",
                    "Today",
                    "Release",
                    "Context and expected outcome",
                    "Source",
                ]
            {
                header = true;
                continue;
            }
            let [title, object, access, status, scope, rule, refs] = row.as_slice() else {
                panic!("{file}: invalid row {row:?}")
            };
            let location = format!("{file} / {title}");
            assert!(
                header,
                "{location}: expected the seven-column control header"
            );
            assert!(titles.insert(title.clone()), "{location}: duplicate title");
            assert!(
                row.iter().all(|s| !s.is_empty()) && rule.len() > 12,
                "{location}: incomplete rule"
            );
            assert!(
                objects.get(object).is_some_and(|m| m.contains(access)),
                "{location}: no {access} rule on {object}"
            );
            assert!(
                valid_status(access, status),
                "{location}: incompatible access and status {access} / {status}"
            );
            assert!(
                valid_release(access, status, scope, &plan),
                "{location}: invalid release scope {scope} for {access} / {status}"
            );
            covered.insert(object.to_owned());
            for key in refs.split(", ") {
                if let Some(other) = seen.insert(key.to_string(), location.clone()) {
                    panic!("{key} assigned twice: {other}, {location}");
                }
                assert!(
                    code.required.remove(key) || code.available.contains(key),
                    "{location}: stale or unknown source {key}"
                );
            }
            *counts.entry(access.to_owned()).or_insert(0usize) += 1;
            *scope_counts.entry(scope.to_owned()).or_insert(0usize) += 1;
            if access == "Write" {
                *writes
                    .entry((scope.to_owned(), status.to_owned()))
                    .or_insert(0usize) += 1;
            }
            if scope == "Required" {
                assert!(proofs.remove(&location), "missing evidence for {location}");
                if matches!(status.as_str(), "Partial" | "Gap" | "Local risk")
                    || (access == "Write" && status != "Routed")
                {
                    incomplete.push(format!("{location} ({access} / {status}) — {rule}"));
                }
            }
        }
        assert!(!titles.is_empty(), "{file}: empty catalog");
    }
    assert!(
        code.required.is_empty(),
        "missing control mappings: {}",
        code.required.into_iter().collect::<Vec<_>>().join(", ")
    );
    assert_eq!(
        covered,
        objects.keys().cloned().collect(),
        "unused object policy"
    );
    println!(
        "{} controls and outcomes, {} source bindings ({required_count} auto-discovered), {family_count} enum families, {} object policies\n{counts:?}\nRelease scope {scope_counts:?}\nConnected writes by scope and status {writes:?}",
        counts.values().sum::<usize>(),
        seen.len(),
        objects.len()
    );
    assert!(proofs.is_empty(), "stale evidence entries: {proofs:?}");
    incomplete.sort();
    assert!(
        incomplete.is_empty(),
        "incomplete required controls:\n{}",
        incomplete.join("\n")
    );
}
