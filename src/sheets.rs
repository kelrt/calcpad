//! Sheets are plain text files in ~/.local/share/calcpad/sheets; index.json holds their order and titles.

use crate::storage::write_atomic;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const STARTER: &str = include_str!("data/starter.txt");

#[derive(Serialize, Deserialize, Default)]
struct Index {
    active: usize,
    sheets: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    file: String,
    title: String,
}

pub struct Sheet {
    pub file: String,
    pub title: String,
    pub text: String,
    pub dirty: bool,
}

pub struct Sheets {
    dir: PathBuf,
    pub list: Vec<Sheet>,
    pub active: usize,
}

impl Sheets {
    /// Opens the sheets below `data_dir`, copying in notes.txt from older versions on first run.
    pub fn load(data_dir: &Path) -> (Self, Option<String>) {
        let dir = data_dir.join("sheets");
        let index: Index = std::fs::read_to_string(dir.join("index.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let mut s = Sheets { dir, list: Vec::new(), active: 0 };
        let mut entries = index.sheets;
        // Files the index doesn't know about are still the user's notes.
        let mut found: Vec<String> = std::fs::read_dir(&s.dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".txt") && !n.starts_with('.') && !entries.iter().any(|e| e.file == *n))
            .collect();
        found.sort();
        entries.extend(found.into_iter().map(|file| Entry { title: file.trim_end_matches(".txt").into(), file }));

        let mut problem = None;
        for (i, e) in entries.into_iter().enumerate() {
            // Never follow a path out of the folder.
            if Path::new(&e.file).file_name() != Some(e.file.as_ref()) {
                continue;
            }
            match std::fs::read_to_string(s.dir.join(&e.file)) {
                Ok(text) => {
                    if i == index.active {
                        s.active = s.list.len();
                    }
                    s.list.push(Sheet { file: e.file, title: e.title, text, dirty: false });
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => problem = Some(format!("Can't open sheet '{}': {err}", e.title)),
            }
        }
        if s.list.is_empty() {
            match std::fs::read_to_string(data_dir.join("notes.txt")) {
                Ok(notes) => s.add("Notes", &notes),
                Err(_) => s.add("Welcome", STARTER),
            }
        }
        (s, problem)
    }

    pub fn current(&self) -> &Sheet {
        &self.list[self.active]
    }

    pub fn current_mut(&mut self) -> &mut Sheet {
        &mut self.list[self.active]
    }

    /// Adds a sheet and makes it active.
    pub fn add(&mut self, title: &str, text: &str) {
        let file = (1..)
            .map(|n| format!("sheet-{n}.txt"))
            .find(|f| !self.dir.join(f).exists() && !self.list.iter().any(|s| s.file == *f))
            .unwrap_or_default();
        self.list.push(Sheet { file, title: title.into(), text: text.into(), dirty: true });
        self.active = self.list.len() - 1;
    }

    /// Moves the file to sheets/trash rather than destroying it.
    pub fn delete(&mut self, i: usize) -> Result<(), String> {
        let path = self.dir.join(&self.list[i].file);
        if path.exists() {
            let trash = self.dir.join("trash");
            let stamp = jiff::Timestamp::now().as_millisecond();
            std::fs::create_dir_all(&trash)
                .and_then(|()| write_atomic(&trash.join(format!("{stamp}-{}", self.list[i].file)), &self.list[i].text))
                .and_then(|()| std::fs::remove_file(&path))
                .map_err(|e| format!("Can't delete sheet: {e}"))?;
        }
        self.list.remove(i);
        if self.list.is_empty() {
            self.add("Sheet 1", "");
        }
        if i < self.active || self.active >= self.list.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.save()
    }

    pub fn swap(&mut self, a: usize, b: usize) {
        self.list.swap(a, b);
        if self.active == a {
            self.active = b;
        } else if self.active == b {
            self.active = a;
        }
    }

    /// Writes changed sheets and the index.
    pub fn save(&mut self) -> Result<(), String> {
        for s in self.list.iter_mut().filter(|s| s.dirty) {
            write_atomic(&self.dir.join(&s.file), &s.text).map_err(|e| format!("Can't save '{}': {e}", s.title))?;
            s.dirty = false;
        }
        let sheets = self.list.iter().map(|s| Entry { file: s.file.clone(), title: s.title.clone() }).collect();
        let text = serde_json::to_string_pretty(&Index { active: self.active, sheets }).map_err(|e| e.to_string())?;
        write_atomic(&self.dir.join("index.json"), &text).map_err(|e| format!("Can't save the sheet list: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("calcpad-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn migrates_notes_and_keeps_the_original() {
        let dir = temp("migrate");
        std::fs::write(dir.join("notes.txt"), "1 + 1").unwrap();
        let (mut s, _) = Sheets::load(&dir);
        assert_eq!(s.current().text, "1 + 1");
        s.current_mut().text = "2 + 2".into();
        s.current_mut().dirty = true;
        s.save().unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("notes.txt")).unwrap(), "1 + 1");
        assert_eq!(Sheets::load(&dir).0.current().text, "2 + 2");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn order_delete_and_lost_index() {
        let dir = temp("sheets");
        let (mut s, _) = Sheets::load(&dir);
        s.add("Two", "2");
        s.add("Three", "3");
        s.swap(2, 1);
        assert_eq!(s.current().title, "Three");
        s.save().unwrap();
        let (mut s, _) = Sheets::load(&dir);
        assert_eq!(s.list.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), ["Welcome", "Three", "Two"]);
        assert_eq!(s.active, 1);
        s.delete(0).unwrap();
        assert_eq!((s.current().title.as_str(), s.list.len()), ("Three", 2));
        assert_eq!(std::fs::read_dir(dir.join("sheets/trash")).unwrap().count(), 1);
        std::fs::write(dir.join("sheets/index.json"), "{oops").unwrap();
        assert_eq!(Sheets::load(&dir).0.list.len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
