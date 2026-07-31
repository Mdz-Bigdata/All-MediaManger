use std::path::PathBuf;

pub fn load_skill_prompt(skill_id: &str, skill_name: &str) -> String {
    let skills_dir =
        std::env::var("SKILLS_DIR").unwrap_or_else(|_| "./data/skills".to_string());
    let skill_dir = PathBuf::from(&skills_dir).join(skill_id);

    if !skill_dir.exists() {
        return format!("[Skill: {} - files not found]", skill_name);
    }

    let mut parts: Vec<String> = Vec::new();
    parts.push(format!("## Skill: {}", skill_name));

    let prompt_files = ["SKILL.md", "skill.md", "prompt.md", "PROMPT.md", "README.md", "readme.md"];

    for pf in &prompt_files {
        let path = skill_dir.join(pf);
        if path.exists() {
            if let Ok(content) = std::fs::read_to_string(&path) {
                parts.push(content);
                break;
            }
        }
    }

    if let Ok(entries) = std::fs::read_dir(&skill_dir) {
        let mut files: Vec<String> = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".md")
                || name.ends_with(".txt")
                || name.ends_with(".json")
                || name.ends_with(".yaml")
                || name.ends_with(".yml")
            {
                files.push(name);
            }
        }
        files.sort();

        for fname in files {
            let fpath = skill_dir.join(&fname);
            if let Ok(content) = std::fs::read_to_string(&fpath) {
                if content.len() > 8000 {
                    parts.push(format!("### File: {}\n{}...(truncated)", fname, &content[..8000]));
                } else {
                    parts.push(format!("### File: {}\n{}", fname, content));
                }
            }
        }
    }

    load_subdirectory_files(&skill_dir, &skill_dir, &mut parts);

    parts.join("\n\n")
}

fn load_subdirectory_files(
    dir: &PathBuf,
    base: &PathBuf,
    parts: &mut Vec<String>,
) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let dir_name = path.file_name().unwrap_or_default().to_string_lossy();
                if dir_name.starts_with('.')
                    || dir_name == "node_modules"
                    || dir_name == ".git"
                    || dir_name == "__pycache__"
                {
                    continue;
                }
                load_subdirectory_files(&path, base, parts);
            }
        }
    }
}

pub fn build_skills_system_prompt(skill_prompts: &[String]) -> String {
    if skill_prompts.is_empty() {
        return String::new();
    }

    let mut prompt = "You have access to the following skills. Use them when relevant to the user's request:\n\n".to_string();
    for sp in skill_prompts {
        prompt.push_str(sp);
        prompt.push_str("\n---\n\n");
    }
    prompt.push_str("When a skill is relevant, follow its instructions and apply its capabilities to assist the user.\n");
    prompt
}
