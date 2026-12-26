fn main() {
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=skills");
    let root = std::path::Path::new("skills")
        .canonicalize()
        .expect("skill resources");
    let mut paths = Vec::new();
    skill_files(&root, &mut paths);
    paths.sort();
    let mut generated = String::from("const SKILL_RESOURCES: &[(&str, &[u8])] = &[\n");
    for p in paths {
        let name = p
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        generated.push_str(&format!(
            "({name:?}, include_bytes!({:?})),\n",
            p.to_string_lossy()
        ));
    }
    generated.push_str("];\n");
    std::fs::write(
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("skill_resources.rs"),
        generated,
    )
    .expect("skill manifest");
    tauri_build::build()
}

fn skill_files(root: &std::path::Path, paths: &mut Vec<std::path::PathBuf>) {
    for item in std::fs::read_dir(root).expect("read skill resources") {
        let p = item.expect("read skill resource").path();
        if p.is_dir() && p.file_name().is_some_and(|s| s != "__pycache__") {
            skill_files(&p, paths);
        } else if p.is_file()
            && p.extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| matches!(s, "py" | "md" | "json" | "docx" | "xlsx" | "zip"))
        {
            paths.push(p);
        }
    }
}
