// SPDX-License-Identifier: GPL-3.0-only

//! Sistema de versionado local estilo Git para proyectos de Typst Studio.
//!
//! Estructura en disco por proyecto (`accounts/<acc>/projects/<prj>/versions/`):
//! - `index.json`: metadatos de ramas, rama activa y lista de commits (snapshots).
//! - `objects/<sha256>`: blobs deduplicados por contenido binario (SHA-256 puro en Rust).
//!
//! Operaciones soportadas:
//! - Detección de cambios en el árbol de trabajo (`Added`, `Modified`, `Deleted`) frente al HEAD.
//! - Creación de commits con hash corto, mensaje, autor, fecha y diff respecto al padre.
//! - Creación, cambio y eliminación de ramas (`main` por defecto).
//! - Restauración no destructiva de cualquier commit previo (actualiza `files/` sin borrar historial).

use super::{normalize_rel_path, now_unix, resolve_safe_rel_path, WorkspaceStore};
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileChangeKind {
    Added,
    Modified,
    Deleted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChange {
    pub rel_path: String,
    pub kind: FileChangeKind,
    #[serde(default)]
    pub size_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionCommit {
    pub id: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    pub branch: String,
    pub message: String,
    #[serde(default)]
    pub author: String,
    pub created_unix: u64,
    /// Mapa `rel_path -> sha256_hex` de todos los archivos del proyecto en esta versión.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    /// Resumen de cambios respecto a `parent_id`.
    #[serde(default)]
    pub changes: Vec<FileChange>,
}

impl VersionCommit {
    pub fn short_id(&self) -> &str {
        let len = self.id.len().min(7);
        &self.id[..len]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectVersionStore {
    #[serde(default = "default_branch_name")]
    pub current_branch: String,
    /// Mapa `nombre_rama -> Option<commit_id>` (HEAD de cada rama).
    #[serde(default = "default_branches_map")]
    pub branches: BTreeMap<String, Option<String>>,
    #[serde(default)]
    pub commits: Vec<VersionCommit>,
}

fn default_branch_name() -> String {
    "main".to_string()
}

fn default_branches_map() -> BTreeMap<String, Option<String>> {
    let mut map = BTreeMap::new();
    map.insert("main".to_string(), None);
    map
}

impl Default for ProjectVersionStore {
    fn default() -> Self {
        Self {
            current_branch: default_branch_name(),
            branches: default_branches_map(),
            commits: Vec::new(),
        }
    }
}

impl ProjectVersionStore {
    pub fn head_commit_id(&self) -> Option<&str> {
        self.branches
            .get(&self.current_branch)
            .and_then(|opt| opt.as_deref())
    }

    pub fn commit_by_id(&self, id: &str) -> Option<&VersionCommit> {
        self.commits.iter().find(|c| c.id == id)
    }

    /// Devuelve el historial de la rama activa (o de `branch`) recorriendo `parent_id` desde su HEAD.
    pub fn branch_history(&self, branch: &str) -> Vec<&VersionCommit> {
        let mut out = Vec::new();
        let mut cursor = self.branches.get(branch).and_then(|o| o.as_deref());
        let mut guard = 0usize;
        while let Some(cid) = cursor {
            guard += 1;
            if guard > 2048 {
                break;
            }
            if let Some(commit) = self.commit_by_id(cid) {
                out.push(commit);
                cursor = commit.parent_id.as_deref();
            } else {
                break;
            }
        }
        out
    }

    /// Devuelve las ramas cuyo HEAD apunta exactamente a `commit_id`.
    pub fn branches_at_commit(&self, commit_id: &str) -> Vec<&str> {
        self.branches
            .iter()
            .filter_map(|(name, head)| {
                if head.as_deref() == Some(commit_id) {
                    Some(name.as_str())
                } else {
                    None
                }
            })
            .collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkingTreeStatus {
    pub changes: Vec<FileChange>,
    pub total_files: usize,
}

impl WorkingTreeStatus {
    pub fn has_changes(&self) -> bool {
        !self.changes.is_empty()
    }
}

impl WorkspaceStore {
    pub fn project_versions_dir(&self, account_id: &str, project_id: &str) -> PathBuf {
        self.project_dir(account_id, project_id).join("versions")
    }

    fn project_versions_index_file(&self, account_id: &str, project_id: &str) -> PathBuf {
        self.project_versions_dir(account_id, project_id)
            .join("index.json")
    }

    fn project_versions_objects_dir(&self, account_id: &str, project_id: &str) -> PathBuf {
        self.project_versions_dir(account_id, project_id)
            .join("objects")
    }

    pub fn load_version_store(&self, account_id: &str, project_id: &str) -> ProjectVersionStore {
        let path = self.project_versions_index_file(account_id, project_id);
        if let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(mut store) = serde_json::from_str::<ProjectVersionStore>(&raw)
        {
            if store.branches.is_empty() {
                store.branches.insert("main".to_string(), None);
            }
            if !store.branches.contains_key(&store.current_branch) {
                store.current_branch = store
                    .branches
                    .keys()
                    .next()
                    .cloned()
                    .unwrap_or_else(|| "main".to_string());
            }
            return store;
        }
        ProjectVersionStore::default()
    }

    fn save_version_store(
        &self,
        account_id: &str,
        project_id: &str,
        store: &ProjectVersionStore,
    ) -> Result<()> {
        let dir = self.project_versions_dir(account_id, project_id);
        std::fs::create_dir_all(&dir)?;
        let json = serde_json::to_string_pretty(store)?;
        std::fs::write(self.project_versions_index_file(account_id, project_id), json)?;
        Ok(())
    }

    /// Escanea `projects/<id>/files/` y compara contra el commit HEAD de la rama activa.
    pub fn working_tree_status(
        &self,
        account_id: &str,
        project_id: &str,
    ) -> Result<WorkingTreeStatus> {
        let vstore = self.load_version_store(account_id, project_id);
        let head_files = vstore
            .head_commit_id()
            .and_then(|cid| vstore.commit_by_id(cid))
            .map(|c| c.files.clone())
            .unwrap_or_default();

        let current_snapshot = self.hash_project_working_files(account_id, project_id)?;
        let changes = compute_snapshot_diff(&head_files, &current_snapshot);

        Ok(WorkingTreeStatus {
            changes,
            total_files: current_snapshot.len(),
        })
    }

    /// Crea una nueva versión (commit) en la rama activa guardando blobs deduplicados en `versions/objects/`.
    pub fn create_version_commit(
        &self,
        account_id: &str,
        project_id: &str,
        message: &str,
        author: &str,
    ) -> Result<VersionCommit> {
        let clean_msg = message.trim();
        if clean_msg.is_empty() {
            bail!("Escribe un mensaje para describir la versión.");
        }

        let mut vstore = self.load_version_store(account_id, project_id);
        let parent_id = vstore.head_commit_id().map(str::to_string);
        let parent_files = parent_id
            .as_deref()
            .and_then(|cid| vstore.commit_by_id(cid))
            .map(|c| c.files.clone())
            .unwrap_or_default();

        let files_dir = self.project_files_dir(account_id, project_id);
        let objects_dir = self.project_versions_objects_dir(account_id, project_id);
        std::fs::create_dir_all(&objects_dir)?;

        let mut current_snapshot: BTreeMap<String, (String, u64)> = BTreeMap::new();
        let mut files_map: BTreeMap<String, String> = BTreeMap::new();
        collect_and_store_blobs(
            &files_dir,
            "",
            &objects_dir,
            &mut current_snapshot,
            &mut files_map,
        )?;

        let changes = compute_snapshot_diff(&parent_files, &current_snapshot);
        if parent_id.is_some() && changes.is_empty() {
            bail!("No hay cambios respecto a la última versión de esta rama.");
        }

        let now = now_unix();
        let mut commit_seed = Vec::with_capacity(256);
        commit_seed.extend_from_slice(vstore.current_branch.as_bytes());
        commit_seed.push(b'\0');
        if let Some(ref pid) = parent_id {
            commit_seed.extend_from_slice(pid.as_bytes());
        }
        commit_seed.push(b'\0');
        commit_seed.extend_from_slice(&now.to_le_bytes());
        commit_seed.push(b'\0');
        commit_seed.extend_from_slice(clean_msg.as_bytes());
        commit_seed.push(b'\0');
        for (path, hash) in &files_map {
            commit_seed.extend_from_slice(path.as_bytes());
            commit_seed.push(b':');
            commit_seed.extend_from_slice(hash.as_bytes());
            commit_seed.push(b'\n');
        }
        // Evita colisión si se hacen dos commits idénticos en el mismo segundo
        commit_seed.extend_from_slice(&(vstore.commits.len() as u64).to_le_bytes());

        let commit_id = sha256_hex(&commit_seed);
        let commit = VersionCommit {
            id: commit_id.clone(),
            parent_id,
            branch: vstore.current_branch.clone(),
            message: clean_msg.to_string(),
            author: if author.trim().is_empty() {
                "Local".to_string()
            } else {
                author.trim().to_string()
            },
            created_unix: now,
            files: files_map,
            changes,
        };

        vstore.commits.push(commit.clone());
        vstore
            .branches
            .insert(vstore.current_branch.clone(), Some(commit_id));
        self.save_version_store(account_id, project_id, &vstore)?;
        Ok(commit)
    }

    /// Crea una nueva rama a partir del HEAD de la rama activa.
    pub fn create_version_branch(
        &self,
        account_id: &str,
        project_id: &str,
        branch_name: &str,
        checkout: bool,
    ) -> Result<String> {
        let clean = sanitize_branch_name(branch_name)?;
        let mut vstore = self.load_version_store(account_id, project_id);
        if vstore.branches.contains_key(&clean) {
            bail!("Ya existe una rama llamada '{clean}'.");
        }
        let head = vstore.head_commit_id().map(str::to_string);
        vstore.branches.insert(clean.clone(), head);
        if checkout {
            vstore.current_branch = clean.clone();
        }
        self.save_version_store(account_id, project_id, &vstore)?;
        Ok(clean)
    }

    /// Cambia a otra rama existente. Si su HEAD tiene un snapshot distinto, restaura los archivos
    /// del proyecto al estado de esa rama.
    pub fn switch_version_branch(
        &self,
        account_id: &str,
        project_id: &str,
        branch_name: &str,
    ) -> Result<Option<String>> {
        let mut vstore = self.load_version_store(account_id, project_id);
        let Some(target_head) = vstore.branches.get(branch_name).cloned() else {
            bail!("La rama '{branch_name}' no existe.");
        };
        if vstore.current_branch == branch_name {
            return Ok(target_head);
        }

        let prev_head = vstore.head_commit_id().map(str::to_string);
        vstore.current_branch = branch_name.to_string();
        self.save_version_store(account_id, project_id, &vstore)?;

        if let Some(ref cid) = target_head
            && prev_head.as_deref() != Some(cid.as_str())
        {
            self.apply_commit_snapshot_to_files(account_id, project_id, &vstore, cid)?;
        }

        Ok(target_head)
    }

    /// Elimina una rama (no permite borrar `main` ni la rama actualmente activa).
    pub fn delete_version_branch(
        &self,
        account_id: &str,
        project_id: &str,
        branch_name: &str,
    ) -> Result<()> {
        if branch_name == "main" {
            bail!("No puedes eliminar la rama principal 'main'.");
        }
        let mut vstore = self.load_version_store(account_id, project_id);
        if vstore.current_branch == branch_name {
            bail!("Cambia a otra rama antes de eliminar '{branch_name}'.");
        }
        if vstore.branches.remove(branch_name).is_none() {
            bail!("La rama '{branch_name}' no existe.");
        }
        self.save_version_store(account_id, project_id, &vstore)?;
        Ok(())
    }

    /// Restaura el directorio `files/` del proyecto al contenido exacto de `commit_id`
    /// sin eliminar ningún commit del historial.
    pub fn restore_version_commit(
        &self,
        account_id: &str,
        project_id: &str,
        commit_id: &str,
    ) -> Result<VersionCommit> {
        let vstore = self.load_version_store(account_id, project_id);
        let commit = vstore
            .commit_by_id(commit_id)
            .cloned()
            .ok_or_else(|| anyhow!("Versión no encontrada."))?;

        self.apply_commit_snapshot_to_files(account_id, project_id, &vstore, &commit.id)?;
        let _ = self.touch_project(account_id, project_id);
        Ok(commit)
    }

    fn apply_commit_snapshot_to_files(
        &self,
        account_id: &str,
        project_id: &str,
        vstore: &ProjectVersionStore,
        commit_id: &str,
    ) -> Result<()> {
        let commit = vstore
            .commit_by_id(commit_id)
            .ok_or_else(|| anyhow!("Versión no encontrada."))?;
        let objects_dir = self.project_versions_objects_dir(account_id, project_id);
        let files_dir = self.project_files_dir(account_id, project_id);

        // Verificar primero que todos los blobs existan antes de tocar `files/`
        for (rel, hash) in &commit.files {
            let blob = objects_dir.join(hash);
            if !blob.is_file() {
                bail!("Falta el objeto almacenado para '{rel}' ({hash}).");
            }
        }

        // Limpiar contenido actual de `files/`
        if files_dir.is_dir() {
            for entry in std::fs::read_dir(&files_dir)? {
                let entry = entry?;
                let p = entry.path();
                if p.is_dir() {
                    std::fs::remove_dir_all(p)?;
                } else {
                    std::fs::remove_file(p)?;
                }
            }
        } else {
            std::fs::create_dir_all(&files_dir)?;
        }

        // Escribir todos los archivos del snapshot
        for (rel, hash) in &commit.files {
            let dst = resolve_safe_rel_path(&files_dir, rel)?;
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(objects_dir.join(hash), &dst)
                .with_context(|| format!("No se pudo restaurar '{rel}'"))?;
        }

        Ok(())
    }

    fn hash_project_working_files(
        &self,
        account_id: &str,
        project_id: &str,
    ) -> Result<BTreeMap<String, (String, u64)>> {
        let files_dir = self.project_files_dir(account_id, project_id);
        let mut out = BTreeMap::new();
        if files_dir.is_dir() {
            collect_file_hashes(&files_dir, "", &mut out)?;
        }
        Ok(out)
    }
}

fn sanitize_branch_name(raw: &str) -> Result<String> {
    let clean = raw.trim().replace(' ', "-");
    if clean.is_empty() {
        bail!("El nombre de la rama no puede estar vacío.");
    }
    if clean.len() > 48 {
        bail!("El nombre de la rama es demasiado largo (máximo 48 caracteres).");
    }
    if !clean
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/' | '.'))
    {
        bail!("Usa solo letras, números, '-', '_', '/' o '.' en el nombre de rama.");
    }
    if clean.starts_with('/') || clean.ends_with('/') || clean.contains("..") {
        bail!("Nombre de rama inválido.");
    }
    Ok(clean)
}

fn collect_file_hashes(
    base: &Path,
    rel_dir: &str,
    out: &mut BTreeMap<String, (String, u64)>,
) -> Result<()> {
    let dir = if rel_dir.is_empty() {
        base.to_path_buf()
    } else {
        resolve_safe_rel_path(base, rel_dir)?
    };
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        let rel = if rel_dir.is_empty() {
            normalize_rel_path(&name)?
        } else {
            normalize_rel_path(&format!("{rel_dir}/{name}"))?
        };
        let path = entry.path();
        if path.is_dir() {
            collect_file_hashes(base, &rel, out)?;
        } else if path.is_file() {
            let bytes = std::fs::read(&path)?;
            let hash = sha256_hex(&bytes);
            out.insert(rel, (hash, bytes.len() as u64));
        }
    }
    Ok(())
}

fn collect_and_store_blobs(
    base: &Path,
    rel_dir: &str,
    objects_dir: &Path,
    snapshot: &mut BTreeMap<String, (String, u64)>,
    files_map: &mut BTreeMap<String, String>,
) -> Result<()> {
    let dir = if rel_dir.is_empty() {
        base.to_path_buf()
    } else {
        resolve_safe_rel_path(base, rel_dir)?
    };
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        let rel = if rel_dir.is_empty() {
            normalize_rel_path(&name)?
        } else {
            normalize_rel_path(&format!("{rel_dir}/{name}"))?
        };
        let path = entry.path();
        if path.is_dir() {
            collect_and_store_blobs(base, &rel, objects_dir, snapshot, files_map)?;
        } else if path.is_file() {
            let bytes = std::fs::read(&path)?;
            let hash = sha256_hex(&bytes);
            let obj_path = objects_dir.join(&hash);
            if !obj_path.exists() {
                std::fs::write(&obj_path, &bytes)?;
            }
            snapshot.insert(rel.clone(), (hash.clone(), bytes.len() as u64));
            files_map.insert(rel, hash);
        }
    }
    Ok(())
}

fn compute_snapshot_diff(
    base: &BTreeMap<String, String>,
    current: &BTreeMap<String, (String, u64)>,
) -> Vec<FileChange> {
    let mut changes = Vec::new();
    for (rel, (hash, size)) in current {
        match base.get(rel) {
            None => changes.push(FileChange {
                rel_path: rel.clone(),
                kind: FileChangeKind::Added,
                size_bytes: *size,
            }),
            Some(prev_hash) if prev_hash != hash => changes.push(FileChange {
                rel_path: rel.clone(),
                kind: FileChangeKind::Modified,
                size_bytes: *size,
            }),
            Some(_) => {}
        }
    }
    for rel in base.keys() {
        if !current.contains_key(rel) {
            changes.push(FileChange {
                rel_path: rel.clone(),
                kind: FileChangeKind::Deleted,
                size_bytes: 0,
            });
        }
    }
    changes
}

/// Implementación pura y determinista de SHA-256 (FIPS 180-4) sin dependencias externas.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{word:08x}");
    }
    hex
}

/// Formatea un timestamp Unix como tiempo relativo amigable ("hace unos segundos", "hace 5 min", etc.).
pub fn format_relative_time(unix_secs: u64, is_es: bool) -> String {
    let now = now_unix();
    let diff = now.saturating_sub(unix_secs);
    if diff < 60 {
        if is_es {
            "hace unos segundos".to_string()
        } else {
            "just now".to_string()
        }
    } else if diff < 3600 {
        let mins = diff / 60;
        if is_es {
            format!("hace {mins} min")
        } else {
            format!("{mins}m ago")
        }
    } else if diff < 86_400 {
        let hrs = diff / 3600;
        if is_es {
            format!("hace {hrs} h")
        } else {
            format!("{hrs}h ago")
        }
    } else {
        let days = diff / 86_400;
        if is_es {
            if days == 1 {
                "hace 1 día".to_string()
            } else {
                format!("hace {days} días")
            }
        } else if days == 1 {
            "1 day ago".to_string()
        } else {
            format!("{days} days ago")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AccountKind;
    use crate::storage::generate_id;

    #[test]
    fn sha256_matches_standard_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn git_like_versions_branches_and_restore_flow() {
        let dir = std::env::temp_dir().join(format!("typst_studio_ver_{}", generate_id("v")));
        let store = WorkspaceStore::new(dir.clone());
        store.ensure_initialized().expect("init");
        let acc = store
            .create_account("Tester", AccountKind::LocalUser, "#3B82F6")
            .expect("acc");
        let proj = store
            .create_project(&acc.id, "Doc Versionado", None, None, None)
            .expect("proj");

        // 1. Working tree inicial tiene main.typ como Added
        let st0 = store.working_tree_status(&acc.id, &proj.id).expect("st0");
        assert!(st0.has_changes());
        assert_eq!(st0.changes.len(), 1);
        assert_eq!(st0.changes[0].kind, FileChangeKind::Added);

        // 2. Primer commit en main
        let c1 = store
            .create_version_commit(&acc.id, &proj.id, "Versión inicial", "Tester")
            .expect("c1");
        assert_eq!(c1.branch, "main");
        assert!(!store
            .working_tree_status(&acc.id, &proj.id)
            .expect("st1")
            .has_changes());

        // 3. Crear rama feature y hacer un segundo commit con archivo nuevo + edición
        store
            .create_version_branch(&acc.id, &proj.id, "borrador-v2", true)
            .expect("branch");
        store
            .write_project_file_text(&acc.id, &proj.id, "main.typ", "= Versión 2")
            .expect("edit");
        store
            .write_project_file_text(&acc.id, &proj.id, "notas.typ", "Notas extra")
            .expect("add");
        let c2 = store
            .create_version_commit(&acc.id, &proj.id, "Cambios en borrador", "Tester")
            .expect("c2");
        assert_eq!(c2.parent_id.as_deref(), Some(c1.id.as_str()));
        assert_eq!(c2.changes.len(), 2);

        // 4. Cambiar de vuelta a main restaura el estado de c1 y elimina notas.typ
        store
            .switch_version_branch(&acc.id, &proj.id, "main")
            .expect("switch main");
        let main_txt = store
            .read_project_file_text(&acc.id, &proj.id, "main.typ")
            .expect("read main");
        assert!(main_txt.contains("Doc Versionado"));
        assert!(store
            .read_project_file_text(&acc.id, &proj.id, "notas.typ")
            .is_err());

        // 5. Restaurar c2 trae de vuelta notas.typ y el texto de v2 sin perder el historial
        store
            .restore_version_commit(&acc.id, &proj.id, &c2.id)
            .expect("restore c2");
        assert_eq!(
            store
                .read_project_file_text(&acc.id, &proj.id, "main.typ")
                .expect("read restored"),
            "= Versión 2"
        );
        assert_eq!(
            store
                .read_project_file_text(&acc.id, &proj.id, "notas.typ")
                .expect("read notas"),
            "Notas extra"
        );

        let vstore = store.load_version_store(&acc.id, &proj.id);
        assert_eq!(vstore.commits.len(), 2);

        let _ = std::fs::remove_dir_all(dir);
    }
}
