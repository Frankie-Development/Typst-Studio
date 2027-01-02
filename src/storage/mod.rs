// SPDX-License-Identifier: GPL-3.0-only

#![allow(dead_code)]

pub mod thumbs;
pub mod versions;

use crate::config::AppConfig;
use crate::models::{
    Account, AccountIndex, AccountKind, Folder, ImageFxRule, ProjectFileEntry, ProjectMeta,
    ProjectSort, TemplateMeta,
};
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static ID_COUNTER: AtomicU64 = AtomicU64::new(1);

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn generate_id(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}_{nanos:x}_{seq:x}")
}

/// Gestor de persistencia local de Typst Studio:
/// - `accounts.json`
/// - `accounts/<account_id>/index.json` + `projects/<project_id>/{files/, thumb.png}`
/// - `templates/index.json` + `templates/<template_id>/{files/, thumb.png}`
#[derive(Clone, Debug)]
pub struct WorkspaceStore {
    root: PathBuf,
}

impl WorkspaceStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn default_location() -> Self {
        Self::new(AppConfig::default_projects_dir())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn accounts_file(&self) -> PathBuf {
        self.root.join("accounts.json")
    }

    fn accounts_dir(&self) -> PathBuf {
        self.root.join("accounts")
    }

    fn account_dir(&self, account_id: &str) -> PathBuf {
        self.accounts_dir().join(account_id)
    }

    fn account_index_file(&self, account_id: &str) -> PathBuf {
        self.account_dir(account_id).join("index.json")
    }

    pub fn project_dir(&self, account_id: &str, project_id: &str) -> PathBuf {
        self.account_dir(account_id)
            .join("projects")
            .join(project_id)
    }

    pub fn project_files_dir(&self, account_id: &str, project_id: &str) -> PathBuf {
        self.project_dir(account_id, project_id).join("files")
    }

    pub fn project_thumb_path(&self, account_id: &str, project_id: &str) -> PathBuf {
        self.project_dir(account_id, project_id).join("thumb.png")
    }

    fn templates_dir(&self) -> PathBuf {
        self.root.join("templates")
    }

    fn templates_index_file(&self) -> PathBuf {
        self.templates_dir().join("index.json")
    }

    pub fn template_dir(&self, template_id: &str) -> PathBuf {
        self.templates_dir().join(template_id)
    }

    pub fn template_files_dir(&self, template_id: &str) -> PathBuf {
        self.template_dir(template_id).join("files")
    }

    pub fn template_thumb_path(&self, template_id: &str) -> PathBuf {
        self.template_dir(template_id).join("thumb.png")
    }

    /// Asegura la estructura inicial en disco, creando un usuario local por defecto
    /// y plantillas iniciales integradas si aún no existen.
    pub fn ensure_initialized(&self) -> Result<()> {
        std::fs::create_dir_all(self.accounts_dir())?;
        std::fs::create_dir_all(self.templates_dir())?;

        let accounts = self.load_accounts();
        if accounts.is_empty() {
            let _ = self.create_account("Personal", AccountKind::LocalUser, "#3B82F6")?;
        }

        let templates = self.load_templates();
        if templates.is_empty() {
            self.seed_builtin_templates()?;
        }

        Ok(())
    }

    // -------------------------------------------------------------------------
    // Cuentas (Usuarios locales y Teams)
    // -------------------------------------------------------------------------

    pub fn load_accounts(&self) -> Vec<Account> {
        let path = self.accounts_file();
        if let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(list) = serde_json::from_str::<Vec<Account>>(&raw) {
                return list;
            }
        Vec::new()
    }

    pub fn save_accounts(&self, accounts: &[Account]) -> Result<()> {
        std::fs::create_dir_all(&self.root)?;
        let json = serde_json::to_string_pretty(accounts)?;
        std::fs::write(self.accounts_file(), json)?;
        Ok(())
    }

    pub fn create_account(
        &self,
        name: &str,
        kind: AccountKind,
        color_hex: &str,
    ) -> Result<Account> {
        let clean = name.trim();
        if clean.is_empty() {
            bail!("El nombre de la cuenta no puede estar vacío.");
        }

        let prefix = match kind {
            AccountKind::LocalUser => "usr",
            AccountKind::Team => "team",
        };
        let account = Account {
            id: generate_id(prefix),
            name: clean.to_string(),
            kind,
            color_hex: if color_hex.trim().is_empty() {
                "#3B82F6".to_string()
            } else {
                color_hex.trim().to_string()
            },
            icon_name: None,
            members: Vec::new(),
            sync_id: None,
            created_unix: now_unix(),
        };

        let mut accounts = self.load_accounts();
        accounts.push(account.clone());
        self.save_accounts(&accounts)?;

        std::fs::create_dir_all(self.account_dir(&account.id).join("projects"))?;
        self.save_account_index(&account.id, &AccountIndex::default())?;
        Ok(account)
    }

    pub fn rename_account(&self, account_id: &str, new_name: &str) -> Result<Account> {
        let clean = new_name.trim();
        if clean.is_empty() {
            bail!("El nombre no puede estar vacío.");
        }
        let mut accounts = self.load_accounts();
        let acc = accounts
            .iter_mut()
            .find(|a| a.id == account_id)
            .ok_or_else(|| anyhow!("Cuenta no encontrada."))?;
        acc.name = clean.to_string();
        let updated = acc.clone();
        self.save_accounts(&accounts)?;
        Ok(updated)
    }

    pub fn delete_account(&self, account_id: &str) -> Result<()> {
        let mut accounts = self.load_accounts();
        if accounts.len() <= 1 {
            bail!("Debe existir al menos un usuario o team.");
        }
        let prev_len = accounts.len();
        accounts.retain(|a| a.id != account_id);
        if accounts.len() == prev_len {
            bail!("Cuenta no encontrada.");
        }
        self.save_accounts(&accounts)?;
        let dir = self.account_dir(account_id);
        if dir.exists() {
            let _ = std::fs::remove_dir_all(dir);
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Índice de cuenta y Carpetas
    // -------------------------------------------------------------------------

    pub fn load_account_index(&self, account_id: &str) -> AccountIndex {
        let path = self.account_index_file(account_id);
        if let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(mut idx) = serde_json::from_str::<AccountIndex>(&raw) {
                idx.projects
                    .retain(|p| self.project_files_dir(account_id, &p.id).is_dir());
                return idx;
            }
        AccountIndex::default()
    }

    pub fn save_account_index(&self, account_id: &str, index: &AccountIndex) -> Result<()> {
        let dir = self.account_dir(account_id);
        std::fs::create_dir_all(&dir)?;
        let json = serde_json::to_string_pretty(index)?;
        std::fs::write(self.account_index_file(account_id), json)?;
        Ok(())
    }

    pub fn create_folder(
        &self,
        account_id: &str,
        name: &str,
        parent_id: Option<String>,
    ) -> Result<Folder> {
        let clean = name.trim();
        if clean.is_empty() {
            bail!("El nombre de la carpeta no puede estar vacío.");
        }
        let mut index = self.load_account_index(account_id);
        if let Some(ref pid) = parent_id
            && !index.folders.iter().any(|f| &f.id == pid) {
                bail!("La carpeta padre no existe.");
            }
        let now = now_unix();
        let folder = Folder {
            id: generate_id("fld"),
            name: clean.to_string(),
            parent_id,
            created_unix: now,
            updated_unix: now,
        };
        index.folders.push(folder.clone());
        self.save_account_index(account_id, &index)?;
        Ok(folder)
    }

    pub fn rename_folder(
        &self,
        account_id: &str,
        folder_id: &str,
        new_name: &str,
    ) -> Result<Folder> {
        let clean = new_name.trim();
        if clean.is_empty() {
            bail!("El nombre de la carpeta no puede estar vacío.");
        }
        let mut index = self.load_account_index(account_id);
        let folder = index
            .folders
            .iter_mut()
            .find(|f| f.id == folder_id)
            .ok_or_else(|| anyhow!("Carpeta no encontrada."))?;
        folder.name = clean.to_string();
        folder.updated_unix = now_unix();
        let updated = folder.clone();
        self.save_account_index(account_id, &index)?;
        Ok(updated)
    }

    /// Elimina una carpeta y reubica sus proyectos y subcarpetas en la carpeta padre
    /// para evitar pérdida accidental de documentos.
    pub fn delete_folder(&self, account_id: &str, folder_id: &str) -> Result<()> {
        let mut index = self.load_account_index(account_id);
        let parent_id = index
            .folders
            .iter()
            .find(|f| f.id == folder_id)
            .map(|f| f.parent_id.clone())
            .ok_or_else(|| anyhow!("Carpeta no encontrada."))?;

        index.folders.retain(|f| f.id != folder_id);
        for child in &mut index.folders {
            if child.parent_id.as_deref() == Some(folder_id) {
                child.parent_id = parent_id.clone();
            }
        }
        for proj in &mut index.projects {
            if proj.folder_id.as_deref() == Some(folder_id) {
                proj.folder_id = parent_id.clone();
            }
        }
        self.save_account_index(account_id, &index)?;
        Ok(())
    }

    pub fn folder_breadcrumbs(index: &AccountIndex, current_folder_id: Option<&str>) -> Vec<Folder> {
        let mut chain = Vec::new();
        let mut cursor = current_folder_id.map(str::to_string);
        let mut guard = 0usize;
        while let Some(fid) = cursor {
            guard += 1;
            if guard > 64 {
                break;
            }
            if let Some(f) = index.folders.iter().find(|f| f.id == fid) {
                chain.push(f.clone());
                cursor = f.parent_id.clone();
            } else {
                break;
            }
        }
        chain.reverse();
        chain
    }

    // -------------------------------------------------------------------------
    // Proyectos Typst (multifichero)
    // -------------------------------------------------------------------------

    pub fn create_project(
        &self,
        account_id: &str,
        name: &str,
        folder_id: Option<String>,
        main_file: Option<&str>,
        template_id: Option<&str>,
    ) -> Result<ProjectMeta> {
        let clean = name.trim();
        if clean.is_empty() {
            bail!("El nombre del proyecto no puede estar vacío.");
        }

        let mut index = self.load_account_index(account_id);
        if let Some(ref fid) = folder_id
            && !index.folders.iter().any(|f| &f.id == fid) {
                bail!("La carpeta destino no existe.");
            }

        let project_id = generate_id("prj");
        let files_dir = self.project_files_dir(account_id, &project_id);
        std::fs::create_dir_all(&files_dir)?;

        let mut resolved_main = normalize_rel_path(main_file.unwrap_or("main.typ"))
            .unwrap_or_else(|_| "main.typ".to_string());
        if resolved_main.is_empty() {
            resolved_main = "main.typ".to_string();
        }

        if let Some(tpl_id) = template_id {
            let templates = self.load_templates();
            let tpl = templates
                .iter()
                .find(|t| t.id == tpl_id)
                .ok_or_else(|| anyhow!("Plantilla no encontrada."))?;
            let tpl_files = self.template_files_dir(&tpl.id);
            if tpl_files.is_dir() {
                copy_dir_recursive(&tpl_files, &files_dir)?;
            }
            let tpl_thumb = self.template_thumb_path(&tpl.id);
            if tpl_thumb.is_file() {
                let _ = std::fs::copy(tpl_thumb, self.project_thumb_path(account_id, &project_id));
            }
            if main_file.is_none() && !tpl.main_file.trim().is_empty() {
                resolved_main = tpl.main_file.clone();
            }
        } else {
            let main_path = resolve_safe_rel_path(&files_dir, &resolved_main)?;
            if let Some(parent) = main_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let starter = format!(
                "#set page(paper: \"a4\", margin: 2.5cm)\n#set text(size: 11pt, lang: \"es\")\n\n= {clean}\n\n"
            );
            std::fs::write(main_path, starter)?;
        }

        let now = now_unix();
        let meta = ProjectMeta {
            id: project_id,
            name: clean.to_string(),
            folder_id,
            main_file: resolved_main,
            template_id: template_id.map(str::to_string),
            image_fx: BTreeMap::new(),
            created_unix: now,
            updated_unix: now,
        };

        index.projects.insert(0, meta.clone());
        self.save_account_index(account_id, &index)?;
        Ok(meta)
    }

    pub fn rename_project(
        &self,
        account_id: &str,
        project_id: &str,
        new_name: &str,
    ) -> Result<ProjectMeta> {
        let clean = new_name.trim();
        if clean.is_empty() {
            bail!("El nombre del proyecto no puede estar vacío.");
        }
        let mut index = self.load_account_index(account_id);
        let proj = index
            .projects
            .iter_mut()
            .find(|p| p.id == project_id)
            .ok_or_else(|| anyhow!("Proyecto no encontrado."))?;
        proj.name = clean.to_string();
        proj.updated_unix = now_unix();
        let updated = proj.clone();
        self.save_account_index(account_id, &index)?;
        Ok(updated)
    }

    pub fn move_project(
        &self,
        account_id: &str,
        project_id: &str,
        new_folder_id: Option<String>,
    ) -> Result<ProjectMeta> {
        let mut index = self.load_account_index(account_id);
        if let Some(ref fid) = new_folder_id
            && !index.folders.iter().any(|f| &f.id == fid) {
                bail!("La carpeta destino no existe.");
            }
        let proj = index
            .projects
            .iter_mut()
            .find(|p| p.id == project_id)
            .ok_or_else(|| anyhow!("Proyecto no encontrado."))?;
        proj.folder_id = new_folder_id;
        proj.updated_unix = now_unix();
        let updated = proj.clone();
        self.save_account_index(account_id, &index)?;
        Ok(updated)
    }

    pub fn duplicate_project(&self, account_id: &str, project_id: &str) -> Result<ProjectMeta> {
        let mut index = self.load_account_index(account_id);
        let orig = index
            .projects
            .iter()
            .find(|p| p.id == project_id)
            .cloned()
            .ok_or_else(|| anyhow!("Proyecto no encontrado."))?;

        let new_id = generate_id("prj");
        let src_files = self.project_files_dir(account_id, project_id);
        let dst_files = self.project_files_dir(account_id, &new_id);
        copy_dir_recursive(&src_files, &dst_files)?;

        let src_thumb = self.project_thumb_path(account_id, project_id);
        if src_thumb.is_file() {
            let _ = std::fs::copy(src_thumb, self.project_thumb_path(account_id, &new_id));
        }

        let now = now_unix();
        let copy_meta = ProjectMeta {
            id: new_id,
            name: format!("{} (copia)", orig.name),
            folder_id: orig.folder_id,
            main_file: orig.main_file,
            template_id: orig.template_id,
            image_fx: orig.image_fx,
            created_unix: now,
            updated_unix: now,
        };
        index.projects.insert(0, copy_meta.clone());
        self.save_account_index(account_id, &index)?;
        Ok(copy_meta)
    }

    pub fn delete_project(&self, account_id: &str, project_id: &str) -> Result<()> {
        let mut index = self.load_account_index(account_id);
        let prev = index.projects.len();
        index.projects.retain(|p| p.id != project_id);
        if index.projects.len() == prev {
            bail!("Proyecto no encontrado.");
        }
        self.save_account_index(account_id, &index)?;
        let dir = self.project_dir(account_id, project_id);
        if dir.exists() {
            let _ = std::fs::remove_dir_all(dir);
        }
        Ok(())
    }

    pub fn touch_project(&self, account_id: &str, project_id: &str) -> Result<()> {
        let mut index = self.load_account_index(account_id);
        if let Some(proj) = index.projects.iter_mut().find(|p| p.id == project_id) {
            proj.updated_unix = now_unix();
            self.save_account_index(account_id, &index)?;
        }
        Ok(())
    }

    pub fn set_project_main_file(
        &self,
        account_id: &str,
        project_id: &str,
        rel_path: &str,
    ) -> Result<()> {
        let norm = normalize_rel_path(rel_path)?;
        let mut index = self.load_account_index(account_id);
        let proj = index
            .projects
            .iter_mut()
            .find(|p| p.id == project_id)
            .ok_or_else(|| anyhow!("Proyecto no encontrado."))?;
        proj.main_file = norm;
        proj.updated_unix = now_unix();
        self.save_account_index(account_id, &index)?;
        Ok(())
    }

    pub fn set_project_image_fx(
        &self,
        account_id: &str,
        project_id: &str,
        rel_path: &str,
        rule: Option<ImageFxRule>,
    ) -> Result<()> {
        let norm = normalize_rel_path(rel_path)?;
        let mut index = self.load_account_index(account_id);
        let proj = index
            .projects
            .iter_mut()
            .find(|p| p.id == project_id)
            .ok_or_else(|| anyhow!("Proyecto no encontrado."))?;
        match rule {
            Some(r) => {
                proj.image_fx.insert(norm, r);
            }
            None => {
                proj.image_fx.remove(&norm);
            }
        }
        proj.updated_unix = now_unix();
        self.save_account_index(account_id, &index)?;
        Ok(())
    }

    fn remap_project_image_fx_prefix(
        &self,
        account_id: &str,
        project_id: &str,
        old_rel: &str,
        new_rel: Option<&str>,
    ) {
        let mut index = self.load_account_index(account_id);
        let Some(proj) = index.projects.iter_mut().find(|p| p.id == project_id) else {
            return;
        };
        if proj.image_fx.is_empty() {
            return;
        }
        let prefix = format!("{old_rel}/");
        let mut changed = false;
        let mut next = BTreeMap::new();
        for (k, v) in std::mem::take(&mut proj.image_fx) {
            if k == old_rel {
                changed = true;
                if let Some(nr) = new_rel {
                    next.insert(nr.to_string(), v);
                }
            } else if let Some(rest) = k.strip_prefix(&prefix) {
                changed = true;
                if let Some(nr) = new_rel {
                    next.insert(format!("{nr}/{rest}"), v);
                }
            } else {
                next.insert(k, v);
            }
        }
        proj.image_fx = next;
        if changed {
            let _ = self.save_account_index(account_id, &index);
        }
    }

    pub fn sort_projects(projects: &mut [ProjectMeta], sort: ProjectSort) {
        match sort {
            ProjectSort::LastModified => {
                projects.sort_by(|a, b| {
                    b.updated_unix
                        .cmp(&a.updated_unix)
                        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                });
            }
            ProjectSort::Name => {
                projects.sort_by_key(|a| a.name.to_lowercase());
            }
            ProjectSort::Created => {
                projects.sort_by(|a, b| {
                    b.created_unix
                        .cmp(&a.created_unix)
                        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                });
            }
        }
    }

    // -------------------------------------------------------------------------
    // Archivos dentro de un proyecto multifichero
    // -------------------------------------------------------------------------

    pub fn list_project_entries(
        &self,
        account_id: &str,
        project_id: &str,
        rel_dir: &str,
    ) -> Result<Vec<ProjectFileEntry>> {
        let base = self.project_files_dir(account_id, project_id);
        let target = if rel_dir.trim().is_empty() {
            base.clone()
        } else {
            resolve_safe_rel_path(&base, rel_dir)?
        };
        if !target.is_dir() {
            return Ok(Vec::new());
        }

        let norm_parent = normalize_rel_path(rel_dir).unwrap_or_default();
        let mut out = Vec::new();
        for entry in std::fs::read_dir(&target)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            let name = entry.file_name().to_string_lossy().to_string();
            let rel_path = if norm_parent.is_empty() {
                name.clone()
            } else {
                format!("{norm_parent}/{name}")
            };
            let modified_unix = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            out.push(ProjectFileEntry {
                rel_path,
                name,
                is_dir: meta.is_dir(),
                size_bytes: if meta.is_file() { meta.len() } else { 0 },
                modified_unix,
            });
        }

        out.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(out)
    }

    pub fn list_project_tree(
        &self,
        account_id: &str,
        project_id: &str,
    ) -> Result<Vec<ProjectFileEntry>> {
        let mut all = Vec::new();
        self.collect_tree_entries(account_id, project_id, "", &mut all)?;
        Ok(all)
    }

    fn collect_tree_entries(
        &self,
        account_id: &str,
        project_id: &str,
        rel_dir: &str,
        out: &mut Vec<ProjectFileEntry>,
    ) -> Result<()> {
        let entries = self.list_project_entries(account_id, project_id, rel_dir)?;
        for entry in entries {
            let is_dir = entry.is_dir;
            let rel = entry.rel_path.clone();
            out.push(entry);
            if is_dir {
                self.collect_tree_entries(account_id, project_id, &rel, out)?;
            }
        }
        Ok(())
    }

    pub fn read_project_file_text(
        &self,
        account_id: &str,
        project_id: &str,
        rel_path: &str,
    ) -> Result<String> {
        let base = self.project_files_dir(account_id, project_id);
        let full = resolve_safe_rel_path(&base, rel_path)?;
        std::fs::read_to_string(&full)
            .with_context(|| format!("No se pudo leer '{}'", full.display()))
    }

    pub fn write_project_file_text(
        &self,
        account_id: &str,
        project_id: &str,
        rel_path: &str,
        content: &str,
    ) -> Result<()> {
        let base = self.project_files_dir(account_id, project_id);
        let full = resolve_safe_rel_path(&base, rel_path)?;
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&full, content)
            .with_context(|| format!("No se pudo guardar '{}'", full.display()))?;
        let _ = self.touch_project(account_id, project_id);
        Ok(())
    }

    pub fn create_project_subdir(
        &self,
        account_id: &str,
        project_id: &str,
        rel_path: &str,
    ) -> Result<()> {
        let base = self.project_files_dir(account_id, project_id);
        let full = resolve_safe_rel_path(&base, rel_path)?;
        std::fs::create_dir_all(full)?;
        let _ = self.touch_project(account_id, project_id);
        Ok(())
    }

    pub fn import_external_file(
        &self,
        account_id: &str,
        project_id: &str,
        dest_rel_dir: &str,
        src_path: &Path,
    ) -> Result<String> {
        if !src_path.is_file() {
            bail!("El archivo origen no existe.");
        }
        let file_name = src_path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| anyhow!("Nombre de archivo inválido."))?;
        let rel = if dest_rel_dir.trim().is_empty() {
            file_name.to_string()
        } else {
            format!("{}/{}", normalize_rel_path(dest_rel_dir)?, file_name)
        };
        let base = self.project_files_dir(account_id, project_id);
        let dst = resolve_safe_rel_path(&base, &rel)?;
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(src_path, dst)?;
        let _ = self.touch_project(account_id, project_id);
        Ok(rel)
    }

    pub fn import_external_dir(
        &self,
        account_id: &str,
        project_id: &str,
        dest_rel_dir: &str,
        src_dir: &Path,
    ) -> Result<String> {
        if !src_dir.is_dir() {
            bail!("La carpeta origen no existe.");
        }
        let dir_name = src_dir
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| anyhow!("Nombre de carpeta inválido."))?;
        let rel = if dest_rel_dir.trim().is_empty() {
            dir_name.to_string()
        } else {
            format!("{}/{}", normalize_rel_path(dest_rel_dir)?, dir_name)
        };
        let base = self.project_files_dir(account_id, project_id);
        let dst = resolve_safe_rel_path(&base, &rel)?;
        copy_dir_recursive(src_dir, &dst)?;
        let _ = self.touch_project(account_id, project_id);
        Ok(rel)
    }

    pub fn import_project_from_files(
        &self,
        account_id: &str,
        folder_id: Option<String>,
        src_files: &[PathBuf],
    ) -> Result<ProjectMeta> {
        let valid: Vec<&PathBuf> = src_files.iter().filter(|p| p.is_file()).collect();
        if valid.is_empty() {
            bail!("No se seleccionaron archivos válidos.");
        }

        let primary_typ = valid
            .iter()
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("main.typ"))
            })
            .or_else(|| {
                valid.iter().find(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("typ"))
                })
            })
            .copied();

        let proj_name = primary_typ
            .or_else(|| valid.first().copied())
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Proyecto importado")
            .to_string();

        let main_file = primary_typ
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("main.typ")
            .to_string();

        let mut index = self.load_account_index(account_id);
        if let Some(ref fid) = folder_id
            && !index.folders.iter().any(|f| &f.id == fid)
        {
            bail!("La carpeta destino no existe.");
        }

        let project_id = generate_id("prj");
        let files_dir = self.project_files_dir(account_id, &project_id);
        std::fs::create_dir_all(&files_dir)?;

        for src in &valid {
            if let Some(fname) = src.file_name().and_then(|n| n.to_str()) {
                let dst = resolve_safe_rel_path(&files_dir, fname)?;
                std::fs::copy(src, dst)?;
            }
        }

        if primary_typ.is_none() && !files_dir.join(&main_file).is_file() {
            std::fs::write(files_dir.join(&main_file), "")?;
        }

        let now = now_unix();
        let meta = ProjectMeta {
            id: project_id,
            name: proj_name,
            folder_id,
            main_file,
            template_id: None,
            image_fx: BTreeMap::new(),
            created_unix: now,
            updated_unix: now,
        };
        index.projects.insert(0, meta.clone());
        self.save_account_index(account_id, &index)?;
        Ok(meta)
    }

    pub fn import_project_from_dir(
        &self,
        account_id: &str,
        folder_id: Option<String>,
        src_dir: &Path,
    ) -> Result<ProjectMeta> {
        if !src_dir.is_dir() {
            bail!("La carpeta origen no existe.");
        }
        let proj_name = src_dir
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Proyecto importado")
            .to_string();

        let mut index = self.load_account_index(account_id);
        if let Some(ref fid) = folder_id
            && !index.folders.iter().any(|f| &f.id == fid)
        {
            bail!("La carpeta destino no existe.");
        }

        let project_id = generate_id("prj");
        let files_dir = self.project_files_dir(account_id, &project_id);
        copy_dir_recursive(src_dir, &files_dir)?;

        // Si la carpeta importada incluye historial exportado por Typst Studio (`.typst-versions/`),
        // restaurarlo en `versions/` y removerlo de `files/` para no ensuciar el árbol editable.
        let imported_versions = files_dir.join(".typst-versions");
        if imported_versions.join("index.json").is_file() {
            let dst_versions = self.project_versions_dir(account_id, &project_id);
            let _ = copy_dir_recursive(&imported_versions, &dst_versions);
            let _ = std::fs::remove_dir_all(&imported_versions);
        }

        let main_file = detect_main_typ(&files_dir).unwrap_or_else(|| "main.typ".to_string());
        if !files_dir.join(&main_file).is_file() {
            std::fs::write(files_dir.join(&main_file), "")?;
        }

        let now = now_unix();
        let meta = ProjectMeta {
            id: project_id,
            name: proj_name,
            folder_id,
            main_file,
            template_id: None,
            image_fx: BTreeMap::new(),
            created_unix: now,
            updated_unix: now,
        };
        index.projects.insert(0, meta.clone());
        self.save_account_index(account_id, &index)?;
        Ok(meta)
    }

    /// Exporta un proyecto completo (archivos + historial de versiones si existe)
    /// dentro de una subcarpeta limpia en `dest_parent_dir`.
    pub fn export_project_to_dir(
        &self,
        account_id: &str,
        project_id: &str,
        dest_parent_dir: &Path,
    ) -> Result<PathBuf> {
        let index = self.load_account_index(account_id);
        let proj = index
            .projects
            .iter()
            .find(|p| p.id == project_id)
            .ok_or_else(|| anyhow!("Proyecto no encontrado."))?;

        let raw_safe: String = proj
            .name
            .chars()
            .map(|c| match c {
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
                _ => c,
            })
            .collect();
        let base_name = raw_safe.trim();
        let base_name = if base_name.is_empty() {
            "proyecto"
        } else {
            base_name
        };

        let mut dst = dest_parent_dir.join(base_name);
        if dst.exists() {
            let mut n = 2usize;
            loop {
                let candidate = dest_parent_dir.join(format!("{base_name} ({n})"));
                if !candidate.exists() {
                    dst = candidate;
                    break;
                }
                n += 1;
            }
        }

        let src_files = self.project_files_dir(account_id, project_id);
        if !src_files.is_dir() {
            bail!("La carpeta de archivos del proyecto no existe.");
        }
        copy_dir_recursive(&src_files, &dst)?;

        let src_versions = self.project_versions_dir(account_id, project_id);
        if src_versions.join("index.json").is_file() {
            let dst_versions = dst.join(".typst-versions");
            copy_dir_recursive(&src_versions, &dst_versions)?;
        }

        Ok(dst)
    }

    /// Exporta un proyecto completo (archivos + metadatos + historial de versiones si existe)
    /// empaquetado como archivo `.zip`.
    pub fn export_project_to_zip(
        &self,
        account_id: &str,
        project_id: &str,
        output_zip: &Path,
    ) -> Result<PathBuf> {
        let index = self.load_account_index(account_id);
        let proj = index
            .projects
            .iter()
            .find(|p| p.id == project_id)
            .ok_or_else(|| anyhow!("Proyecto no encontrado."))?;

        let src_files = self.project_files_dir(account_id, project_id);
        if !src_files.is_dir() {
            bail!("La carpeta de archivos del proyecto no existe.");
        }

        let target_path = if output_zip
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
        {
            output_zip.to_path_buf()
        } else {
            output_zip.with_extension("zip")
        };

        if let Some(parent) = target_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }

        let file = std::fs::File::create(&target_path)
            .with_context(|| format!("No se pudo crear '{}'", target_path.display()))?;
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        // Metadatos del proyecto (nombre, archivo principal y efectos no destructivos)
        let manifest = ExportedProjectManifest {
            name: proj.name.clone(),
            main_file: proj.main_file.clone(),
            image_fx: proj.image_fx.clone(),
        };
        if let Ok(json) = serde_json::to_vec_pretty(&manifest) {
            zip.start_file(".typst-project.json", opts)?;
            zip.write_all(&json)?;
        }

        // Archivos del proyecto
        add_dir_to_zip(&mut zip, &src_files, "", opts)?;

        // Historial de versiones estilo Git si existe
        let src_versions = self.project_versions_dir(account_id, project_id);
        if src_versions.join("index.json").is_file() {
            add_dir_to_zip(&mut zip, &src_versions, ".typst-versions", opts)?;
        }

        zip.finish()?;
        Ok(target_path)
    }

    /// Importa un proyecto desde un archivo `.zip`, descomprimiéndolo de forma segura
    /// (con protección contra Zip Slip) y restaurando sus metadatos y versiones si existen.
    pub fn import_project_from_zip(
        &self,
        account_id: &str,
        folder_id: Option<String>,
        zip_path: &Path,
    ) -> Result<ProjectMeta> {
        if !zip_path.is_file() {
            bail!("El archivo .zip seleccionado no existe.");
        }

        let mut index = self.load_account_index(account_id);
        if let Some(ref fid) = folder_id
            && !index.folders.iter().any(|f| &f.id == fid)
        {
            bail!("La carpeta destino no existe.");
        }

        let file = std::fs::File::open(zip_path)
            .with_context(|| format!("No se pudo abrir '{}'", zip_path.display()))?;
        let mut archive = ZipArchive::new(file)
            .with_context(|| format!("El archivo '{}' no es un .zip válido.", zip_path.display()))?;

        let staging_dir = std::env::temp_dir().join(format!(
            "typst_studio_import_{}",
            generate_id("zip")
        ));
        std::fs::create_dir_all(&staging_dir)?;

        let extract_res: Result<()> = (|| {
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i)?;
                let Some(rel_path) = entry.enclosed_name() else {
                    continue;
                };
                let out_path = staging_dir.join(rel_path);
                if entry.is_dir() {
                    std::fs::create_dir_all(&out_path)?;
                } else {
                    if let Some(parent) = out_path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    let mut out_file = std::fs::File::create(&out_path)?;
                    std::io::copy(&mut entry, &mut out_file)?;
                }
            }
            Ok(())
        })();

        if let Err(err) = extract_res {
            let _ = std::fs::remove_dir_all(&staging_dir);
            return Err(err);
        }

        // Si el .zip contiene una sola carpeta raíz contenedora (ej. `MiProyecto/main.typ`),
        // desempaquetar esa carpeta para que los archivos queden en la raíz del proyecto.
        let mut content_root = staging_dir.clone();
        if let Ok(entries) = std::fs::read_dir(&staging_dir) {
            let items: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            if items.len() == 1
                && items[0].is_dir()
                && items[0]
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n != ".typst-versions" && n != "__MACOSX")
            {
                content_root = items[0].clone();
            }
        }

        let manifest_path = content_root.join(".typst-project.json");
        let manifest: Option<ExportedProjectManifest> = if manifest_path.is_file() {
            let parsed = std::fs::read_to_string(&manifest_path)
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok());
            let _ = std::fs::remove_file(&manifest_path);
            parsed
        } else {
            None
        };

        let fallback_name = zip_path
            .file_stem()
            .and_then(|n| n.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Proyecto importado")
            .to_string();
        let proj_name = manifest
            .as_ref()
            .map(|m| m.name.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback_name);

        let project_id = generate_id("prj");
        let files_dir = self.project_files_dir(account_id, &project_id);
        let copy_res = copy_dir_recursive(&content_root, &files_dir);
        let _ = std::fs::remove_dir_all(&staging_dir);
        copy_res?;

        // Restaurar historial de versiones si el .zip incluía `.typst-versions/`
        let imported_versions = files_dir.join(".typst-versions");
        if imported_versions.join("index.json").is_file() {
            let dst_versions = self.project_versions_dir(account_id, &project_id);
            let _ = copy_dir_recursive(&imported_versions, &dst_versions);
            let _ = std::fs::remove_dir_all(&imported_versions);
        }

        let manifest_main = manifest
            .as_ref()
            .map(|m| m.main_file.trim().to_string())
            .filter(|m| !m.is_empty() && files_dir.join(m).is_file());
        let main_file = manifest_main
            .or_else(|| detect_main_typ(&files_dir))
            .unwrap_or_else(|| "main.typ".to_string());
        if !files_dir.join(&main_file).is_file() {
            std::fs::write(files_dir.join(&main_file), "")?;
        }

        let image_fx = manifest.map(|m| m.image_fx).unwrap_or_default();
        let now = now_unix();
        let meta = ProjectMeta {
            id: project_id,
            name: proj_name,
            folder_id,
            main_file,
            template_id: None,
            image_fx,
            created_unix: now,
            updated_unix: now,
        };
        index.projects.insert(0, meta.clone());
        self.save_account_index(account_id, &index)?;
        Ok(meta)
    }

    pub fn import_project_from_staged_dir(
        &self,
        account_id: &str,
        name: &str,
        folder_id: Option<String>,
        src_dir: &Path,
        entrypoint: &str,
        thumb_path: Option<&Path>,
    ) -> Result<ProjectMeta> {
        if !src_dir.is_dir() {
            bail!("La carpeta de plantilla descargada no existe.");
        }
        let clean = name.trim();
        let proj_name = if clean.is_empty() {
            "Proyecto Universe".to_string()
        } else {
            clean.to_string()
        };

        let mut index = self.load_account_index(account_id);
        if let Some(ref fid) = folder_id
            && !index.folders.iter().any(|f| &f.id == fid)
        {
            bail!("La carpeta destino no existe.");
        }

        let project_id = generate_id("prj");
        let files_dir = self.project_files_dir(account_id, &project_id);
        copy_dir_recursive(src_dir, &files_dir)?;

        if let Some(tp) = thumb_path
            && tp.is_file()
        {
            let _ = std::fs::copy(tp, self.project_thumb_path(account_id, &project_id));
        }

        let main_file = if !entrypoint.trim().is_empty() {
            normalize_rel_path(entrypoint).unwrap_or_else(|_| "main.typ".to_string())
        } else {
            detect_main_typ(&files_dir).unwrap_or_else(|| "main.typ".to_string())
        };
        if !files_dir.join(&main_file).is_file() {
            let detected = detect_main_typ(&files_dir).unwrap_or(main_file);
            let now = now_unix();
            let meta = ProjectMeta {
                id: project_id,
                name: proj_name,
                folder_id,
                main_file: detected,
                template_id: None,
                image_fx: BTreeMap::new(),
                created_unix: now,
                updated_unix: now,
            };
            index.projects.insert(0, meta.clone());
            self.save_account_index(account_id, &index)?;
            return Ok(meta);
        }

        let now = now_unix();
        let meta = ProjectMeta {
            id: project_id,
            name: proj_name,
            folder_id,
            main_file,
            template_id: None,
            image_fx: BTreeMap::new(),
            created_unix: now,
            updated_unix: now,
        };
        index.projects.insert(0, meta.clone());
        self.save_account_index(account_id, &index)?;
        Ok(meta)
    }

    pub fn rename_project_entry(
        &self,
        account_id: &str,
        project_id: &str,
        old_rel_path: &str,
        new_name: &str,
    ) -> Result<String> {
        let clean = new_name.trim();
        if clean.is_empty() || clean.contains('/') || clean.contains('\\') {
            bail!("Nombre de archivo o carpeta inválido.");
        }
        let norm_old = normalize_rel_path(old_rel_path)?;
        let new_rel = match norm_old.rsplit_once('/') {
            Some((parent, _)) => format!("{parent}/{clean}"),
            None => clean.to_string(),
        };
        let base = self.project_files_dir(account_id, project_id);
        let src = resolve_safe_rel_path(&base, &norm_old)?;
        let dst = resolve_safe_rel_path(&base, &new_rel)?;
        if dst.exists() {
            bail!("Ya existe un archivo o carpeta con ese nombre.");
        }
        std::fs::rename(src, dst)?;
        self.remap_project_image_fx_prefix(account_id, project_id, &norm_old, Some(&new_rel));
        let _ = self.touch_project(account_id, project_id);
        Ok(new_rel)
    }

    /// Mueve un archivo o subcarpeta dentro de `projects/<id>/files/` hacia `dest_dir_rel`
    /// (`""` representa la raíz del proyecto).
    pub fn move_project_entry(
        &self,
        account_id: &str,
        project_id: &str,
        src_rel_path: &str,
        dest_dir_rel: &str,
    ) -> Result<String> {
        let norm_src = normalize_rel_path(src_rel_path)?;
        if norm_src.is_empty() {
            bail!("Ruta origen inválida.");
        }
        let norm_dest = if dest_dir_rel.trim().is_empty() {
            String::new()
        } else {
            normalize_rel_path(dest_dir_rel)?
        };

        // Impedir mover una carpeta dentro de sí misma o de sus descendientes
        if !norm_dest.is_empty()
            && (norm_dest == norm_src || norm_dest.starts_with(&format!("{norm_src}/")))
        {
            bail!("No puedes mover una carpeta dentro de sí misma.");
        }

        let name = norm_src
            .rsplit_once('/')
            .map(|(_, n)| n)
            .unwrap_or(&norm_src);
        let new_rel = if norm_dest.is_empty() {
            name.to_string()
        } else {
            format!("{norm_dest}/{name}")
        };
        if new_rel == norm_src {
            return Ok(norm_src);
        }

        let base = self.project_files_dir(account_id, project_id);
        let src = resolve_safe_rel_path(&base, &norm_src)?;
        let dst = resolve_safe_rel_path(&base, &new_rel)?;
        if !src.exists() {
            bail!("El elemento origen no existe.");
        }
        if dst.exists() {
            bail!("Ya existe '{name}' en la carpeta destino.");
        }
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::rename(src, dst)?;
        self.remap_project_image_fx_prefix(account_id, project_id, &norm_src, Some(&new_rel));
        let _ = self.touch_project(account_id, project_id);
        Ok(new_rel)
    }

    pub fn delete_project_entry(
        &self,
        account_id: &str,
        project_id: &str,
        rel_path: &str,
    ) -> Result<()> {
        let base = self.project_files_dir(account_id, project_id);
        let target = resolve_safe_rel_path(&base, rel_path)?;
        if target.is_dir() {
            std::fs::remove_dir_all(target)?;
        } else if target.is_file() {
            std::fs::remove_file(target)?;
        }
        if let Ok(norm) = normalize_rel_path(rel_path) {
            self.remap_project_image_fx_prefix(account_id, project_id, &norm, None);
        }
        let _ = self.touch_project(account_id, project_id);
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Plantillas locales
    // -------------------------------------------------------------------------

    pub fn load_templates(&self) -> Vec<TemplateMeta> {
        let path = self.templates_index_file();
        if let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(mut list) = serde_json::from_str::<Vec<TemplateMeta>>(&raw) {
                list.retain(|t| self.template_files_dir(&t.id).is_dir());
                return list;
            }
        Vec::new()
    }

    pub fn save_templates(&self, templates: &[TemplateMeta]) -> Result<()> {
        std::fs::create_dir_all(self.templates_dir())?;
        let json = serde_json::to_string_pretty(templates)?;
        std::fs::write(self.templates_index_file(), json)?;
        Ok(())
    }

    pub fn import_template_from_file(
        &self,
        name: &str,
        description: &str,
        category: &str,
        src_typ_file: &Path,
    ) -> Result<TemplateMeta> {
        if !src_typ_file.is_file() {
            bail!("El archivo de plantilla no existe.");
        }
        let clean = name.trim();
        if clean.is_empty() {
            bail!("El nombre de la plantilla no puede estar vacío.");
        }
        let id = generate_id("tpl");
        let files_dir = self.template_files_dir(&id);
        std::fs::create_dir_all(&files_dir)?;
        std::fs::copy(src_typ_file, files_dir.join("main.typ"))?;

        let meta = TemplateMeta {
            id,
            name: clean.to_string(),
            description: description.trim().to_string(),
            category: if category.trim().is_empty() {
                "Personalizada".to_string()
            } else {
                category.trim().to_string()
            },
            main_file: "main.typ".to_string(),
            is_builtin: false,
            created_unix: now_unix(),
        };

        let mut list = self.load_templates();
        list.insert(0, meta.clone());
        self.save_templates(&list)?;
        Ok(meta)
    }

    pub fn import_template_from_dir(
        &self,
        name: &str,
        description: &str,
        category: &str,
        src_dir: &Path,
        main_file: Option<&str>,
    ) -> Result<TemplateMeta> {
        if !src_dir.is_dir() {
            bail!("La carpeta de plantilla no existe.");
        }
        let clean = name.trim();
        if clean.is_empty() {
            bail!("El nombre de la plantilla no puede estar vacío.");
        }
        let id = generate_id("tpl");
        let files_dir = self.template_files_dir(&id);
        copy_dir_recursive(src_dir, &files_dir)?;

        let detected_main = main_file
            .map(|s| normalize_rel_path(s).unwrap_or_else(|_| "main.typ".to_string()))
            .or_else(|| detect_main_typ(&files_dir))
            .unwrap_or_else(|| "main.typ".to_string());

        let meta = TemplateMeta {
            id,
            name: clean.to_string(),
            description: description.trim().to_string(),
            category: if category.trim().is_empty() {
                "Personalizada".to_string()
            } else {
                category.trim().to_string()
            },
            main_file: detected_main,
            is_builtin: false,
            created_unix: now_unix(),
        };

        let mut list = self.load_templates();
        list.insert(0, meta.clone());
        self.save_templates(&list)?;
        Ok(meta)
    }

    pub fn delete_template(&self, template_id: &str) -> Result<()> {
        let mut list = self.load_templates();
        let prev = list.len();
        list.retain(|t| t.id != template_id);
        if list.len() == prev {
            bail!("Plantilla no encontrada.");
        }
        self.save_templates(&list)?;
        let dir = self.template_dir(template_id);
        if dir.exists() {
            let _ = std::fs::remove_dir_all(dir);
        }
        Ok(())
    }

    fn seed_builtin_templates(&self) -> Result<()> {
        let mut list = Vec::new();
        let builtins: &[(&str, &str, &str, &str)] = &[
            (
                "Documento formal",
                "Carta o documento oficial A4 con tipografía serif y fecha automática.",
                "Formal",
                r#"#set page(
  paper: "a4",
  margin: (top: 2.5cm, bottom: 2.5cm, left: 2.7cm, right: 2.7cm),
)
#set text(font: "Times New Roman", size: 11pt, lang: "es")
#set par(justify: true, leading: 0.75em, spacing: 1em)

#let hoy = datetime.today()
#let meses = (
  "enero", "febrero", "marzo", "abril", "mayo", "junio",
  "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre",
)

#align(center)[
  #text(size: 15pt, weight: "bold")[TÍTULO DEL DOCUMENTO]
]

#v(0.5cm)

#align(right)[
  Lima, #hoy.day() de #meses.at(hoy.month() - 1) de #hoy.year()
]

#v(0.8cm)

Estimados señores:

Escriba aquí el cuerpo principal del documento.
"#,
            ),
            (
                "Informe técnico",
                "Artículo estructurado con portada limpia, secciones numeradas y tabla de ejemplo.",
                "Académico",
                r#"#set page(paper: "a4", margin: 2.2cm, numbering: "1 / 1")
#set text(size: 11pt, lang: "es")
#set heading(numbering: "1.1")
#set par(justify: true)

#align(center)[
  #text(size: 18pt, weight: "bold")[Informe Técnico]
  #v(4pt)
  #text(size: 11pt, fill: luma(100))[HeroZaGa Studios · #datetime.today().display()]
]

#v(1em)

= Introducción

Describe aquí el objetivo y alcance del informe.

= Metodología

== Arquitectura

Detalla los componentes principales del sistema.

#table(
  columns: (auto, 1fr),
  inset: 8pt,
  [*Componente*], [*Descripción*],
  [Motor], [Compilación incremental en tiempo real],
  [Exportación], [Salida directa a PDF, PNG y SVG],
)

= Conclusiones

Resumen de los resultados obtenidos.
"#,
            ),
        ];

        let now = now_unix();
        for (name, desc, cat, content) in builtins {
            let id = generate_id("tpl");
            let files_dir = self.template_files_dir(&id);
            std::fs::create_dir_all(&files_dir)?;
            std::fs::write(files_dir.join("main.typ"), content)?;
            list.push(TemplateMeta {
                id,
                name: (*name).to_string(),
                description: (*desc).to_string(),
                category: (*cat).to_string(),
                main_file: "main.typ".to_string(),
                is_builtin: true,
                created_unix: now,
            });
        }
        self.save_templates(&list)?;
        Ok(())
    }
}

pub fn normalize_rel_path(raw: &str) -> Result<String> {
    let cleaned = raw.trim().replace('\\', "/");
    let mut parts = Vec::new();
    for comp in Path::new(&cleaned).components() {
        match comp {
            Component::Normal(os) => {
                let s = os.to_string_lossy();
                if !s.is_empty() {
                    parts.push(s.to_string());
                }
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("Ruta relativa no permitida: '{raw}'");
            }
        }
    }
    Ok(parts.join("/"))
}

pub fn resolve_safe_rel_path(base: &Path, rel: &str) -> Result<PathBuf> {
    let norm = normalize_rel_path(rel)?;
    if norm.is_empty() {
        bail!("La ruta relativa no puede estar vacía.");
    }
    let mut out = base.to_path_buf();
    for part in norm.split('/') {
        out.push(part);
    }
    Ok(out)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ExportedProjectManifest {
    name: String,
    main_file: String,
    #[serde(default)]
    image_fx: BTreeMap<String, ImageFxRule>,
}

fn add_dir_to_zip<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    src_dir: &Path,
    prefix: &str,
    opts: SimpleFileOptions,
) -> Result<()> {
    for entry in std::fs::read_dir(src_dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let zip_rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let ty = entry.file_type()?;
        if ty.is_dir() {
            add_dir_to_zip(zip, &path, &zip_rel, opts)?;
        } else if ty.is_file() {
            zip.start_file(&zip_rel, opts)?;
            let mut f = std::fs::File::open(&path)?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)?;
            zip.write_all(&buf)?;
        }
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path)?;
        } else if ty.is_file() {
            std::fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

fn detect_main_typ(dir: &Path) -> Option<String> {
    if dir.join("main.typ").is_file() {
        return Some("main.typ".to_string());
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file()
            && p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("typ"))
        {
            return p.file_name().map(|n| n.to_string_lossy().to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(label: &str) -> WorkspaceStore {
        let dir = std::env::temp_dir().join(format!(
            "typst_studio_test_{label}_{}",
            generate_id("t")
        ));
        let store = WorkspaceStore::new(dir);
        store.ensure_initialized().expect("init store");
        store
    }

    #[test]
    fn accounts_folders_projects_and_templates_flow() {
        let store = temp_store("full_flow");

        // 1. Cuenta por defecto + creación de Team
        let accounts = store.load_accounts();
        assert_eq!(accounts.len(), 1);
        let team = store
            .create_account("Equipo Legal", AccountKind::Team, "#10B981")
            .expect("create team");
        assert_eq!(team.kind, AccountKind::Team);
        assert_eq!(store.load_accounts().len(), 2);

        // 2. Carpetas anidadas + breadcrumbs
        let f_root = store
            .create_folder(&team.id, "Trámites", None)
            .expect("create root folder");
        let f_sub = store
            .create_folder(&team.id, "ONP", Some(f_root.id.clone()))
            .expect("create sub folder");
        let idx = store.load_account_index(&team.id);
        let crumbs = WorkspaceStore::folder_breadcrumbs(&idx, Some(&f_sub.id));
        assert_eq!(crumbs.len(), 2);
        assert_eq!(crumbs[0].name, "Trámites");
        assert_eq!(crumbs[1].name, "ONP");

        // 3. Proyecto desde plantilla integrada
        let templates = store.load_templates();
        assert!(templates.len() >= 2);
        let proj = store
            .create_project(
                &team.id,
                "Carta Poder",
                Some(f_sub.id.clone()),
                None,
                Some(&templates[0].id),
            )
            .expect("create project from template");
        let content = store
            .read_project_file_text(&team.id, &proj.id, &proj.main_file)
            .expect("read main.typ");
        assert!(content.contains("TÍTULO DEL DOCUMENTO"));

        // 4. Archivos multifichero dentro del proyecto + protección path traversal
        store
            .create_project_subdir(&team.id, &proj.id, "secciones")
            .expect("create subdir");
        store
            .write_project_file_text(&team.id, &proj.id, "secciones/intro.typ", "= Intro")
            .expect("write sub file");
        let tree = store
            .list_project_tree(&team.id, &proj.id)
            .expect("list tree");
        assert!(tree.iter().any(|e| e.rel_path == "secciones/intro.typ"));
        assert!(store
            .read_project_file_text(&team.id, &proj.id, "../escape.typ")
            .is_err());

        // 5. Eliminar carpeta reubica el proyecto a la carpeta padre
        store
            .delete_folder(&team.id, &f_sub.id)
            .expect("delete sub folder");
        let idx_after = store.load_account_index(&team.id);
        let moved = idx_after
            .projects
            .iter()
            .find(|p| p.id == proj.id)
            .expect("project preserved");
        assert_eq!(moved.folder_id.as_deref(), Some(f_root.id.as_str()));

        // Limpieza
        let _ = std::fs::remove_dir_all(store.root());
    }
}
