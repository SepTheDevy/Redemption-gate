//! The class files on the script class path and the native methods they declare.
//!
//! The class path is searched like the VM searches it: entries in order, the first entry holding a class wins. A
//! directory entry holds `<name>.class` files below it, a file entry is opened as a ZIP whatever its extension.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use super::classfile::{self, ACC_PRIVATE, ACC_PUBLIC};

/// One class file found on the class path.
#[derive(Clone, Debug)]
pub struct ClassFile {
    /// Internal binary name (`/`-separated), from the file's location.
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Every class file on the class path, the first occurrence of each name, in class-name (byte) order.
pub fn class_files(entries: &[impl AsRef<Path>]) -> io::Result<Vec<ClassFile>> {
    let mut found: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for entry in entries {
        let entry = entry.as_ref();
        if entry.is_dir() {
            scan_dir(entry, "", &mut found)?;
        } else if entry.is_file() {
            scan_zip(entry, &mut found)?;
        }
    }
    Ok(found
        .into_iter()
        .map(|(name, bytes)| ClassFile { name, bytes })
        .collect())
}

fn scan_dir(dir: &Path, prefix: &str, found: &mut BTreeMap<String, Vec<u8>>) -> io::Result<()> {
    let mut names: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    names.sort_by_key(|e| e.file_name());
    for e in names {
        let Some(file_name) = e.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let path = e.path();
        if path.is_dir() {
            scan_dir(&path, &format!("{prefix}{file_name}/"), found)?;
        } else if let Some(stem) = file_name.strip_suffix(".class") {
            let name = format!("{prefix}{stem}");
            if let std::collections::btree_map::Entry::Vacant(slot) = found.entry(name) {
                slot.insert(std::fs::read(&path)?);
            }
        }
    }
    Ok(())
}

fn scan_zip(path: &Path, found: &mut BTreeMap<String, Vec<u8>>) -> io::Result<()> {
    let mut zip = zip::ZipArchive::new(File::open(path)?).map_err(io::Error::other)?;
    for i in 0..zip.len() {
        let mut member = zip.by_index(i).map_err(io::Error::other)?;
        if !member.is_file() {
            continue;
        }
        let Some(stem) = member
            .name()
            .ok()
            .and_then(|n| n.strip_suffix(".class").map(str::to_owned))
        else {
            continue;
        };
        if found.contains_key(&stem) {
            continue;
        }
        let mut bytes = Vec::new();
        member.read_to_end(&mut bytes)?;
        found.insert(stem, bytes);
    }
    Ok(())
}

/// One declared native method.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NativeDecl {
    /// Internal binary name of the declaring class.
    pub class: String,
    pub method: String,
    /// The JVM method descriptor exactly as stored in the class file.
    pub descriptor: String,
    /// `true`: the native receives the class; `false`: it receives the object.
    pub is_static: bool,
    /// The method's access flags.
    pub access: u16,
}

impl NativeDecl {
    /// `"static"` or `"instance"` (the `kind` column of `natives.tsv`).
    pub fn kind(&self) -> &'static str {
        if self.is_static { "static" } else { "instance" }
    }

    /// `"public"`, `"private"`, `"protected"` or `"package"` (the `access` column of `natives.tsv`).
    pub fn access_text(&self) -> &'static str {
        if self.access & ACC_PUBLIC != 0 {
            "public"
        } else if self.access & ACC_PRIVATE != 0 {
            "private"
        } else if self.access & 0x0004 != 0 {
            "protected"
        } else {
            "package"
        }
    }
}

/// A class file that was skipped while listing natives, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub name: String,
    pub reason: String,
}

/// The native methods declared by the class files, in class-name order, then in the order of each class's method
/// table (the order of `natives.tsv`). A class file that cannot be parsed, or whose own name differs from its
/// location (the VM could not load it under that name), contributes nothing and is reported.
pub fn native_decls(classes: &[ClassFile]) -> (Vec<NativeDecl>, Vec<Skipped>) {
    let mut decls = Vec::new();
    let mut skipped = Vec::new();
    for c in classes {
        let info = match classfile::parse(&c.bytes) {
            Ok(info) => info,
            Err(e) => {
                skipped.push(Skipped {
                    name: c.name.clone(),
                    reason: e.to_string(),
                });
                continue;
            }
        };
        if info.name != c.name {
            skipped.push(Skipped {
                name: c.name.clone(),
                reason: format!("class file declares {}", info.name),
            });
            continue;
        }
        decls.extend(
            info.methods
                .iter()
                .filter(|m| m.is_native())
                .map(|m| NativeDecl {
                    class: info.name.clone(),
                    method: m.name.clone(),
                    descriptor: m.descriptor.clone(),
                    is_static: m.is_static(),
                    access: m.access,
                }),
        );
    }
    (decls, skipped)
}
