//! Mojang `version_manifest_v2.json` catalog and multi-version downloader (Old Alpha/Beta to Latest).
//! Downloads, verifies, and caches official Mojang version manifests, client JARs, and assets,
//! and packages non-native versions' textures/sounds as optional resource packs for the 26.3 engine.
use crate::{
    Result,
    official_install::{Download, InstallStage, hash, install_with_controls, metadata_bytes, official_url},
};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
};

const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VersionKind {
    Release,
    Snapshot,
    OldBeta,
    OldAlpha,
}

impl VersionKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Release => "Release",
            Self::Snapshot => "Snapshot",
            Self::OldBeta => "Old Beta",
            Self::OldAlpha => "Old Alpha",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionEntry {
    pub id: String,
    pub kind: VersionKind,
    pub url: String,
    pub sha1: String,
    pub released: String,
}

impl VersionEntry {
    pub fn release_date(&self) -> &str {
        self.released.split('T').next().unwrap_or(&self.released)
    }

    pub fn is_native_engine(&self) -> bool {
        is_native_engine(&self.id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionCatalog {
    pub latest_release: String,
    pub latest_snapshot: String,
    pub versions: Vec<VersionEntry>,
}

impl VersionCatalog {
    pub fn parse(text: &str) -> Result<Self> {
        let json: Value =
            serde_json::from_str(text).map_err(|e| format!("Mojang version list error: {e}"))?;
        let versions_raw = json["versions"]
            .as_array()
            .ok_or("Mojang version list has no versions")?;
        let mut versions = Vec::with_capacity(versions_raw.len());
        for v in versions_raw {
            let Some(kind) = v["type"].as_str().and_then(|t| match t {
                "release" => Some(VersionKind::Release),
                "snapshot" => Some(VersionKind::Snapshot),
                "old_beta" => Some(VersionKind::OldBeta),
                "old_alpha" => Some(VersionKind::OldAlpha),
                _ => None,
            }) else {
                continue;
            };
            let Some(id) = v["id"].as_str().filter(|id| safe_version_id(id).is_ok()) else {
                continue;
            };
            let Some(url) = v["url"].as_str().filter(|u| official_url(u).is_ok()) else {
                continue;
            };
            let Some(sha1) = v["sha1"]
                .as_str()
                .filter(|s| s.len() == 40 && s.bytes().all(|c| c.is_ascii_hexdigit()))
            else {
                continue;
            };
            versions.push(VersionEntry {
                id: id.to_owned(),
                kind,
                url: url.to_owned(),
                sha1: sha1.to_owned(),
                released: v["releaseTime"].as_str().unwrap_or("").to_owned(),
            });
        }
        let latest = |key: &str| json["latest"][key].as_str().unwrap_or("").to_owned();
        Ok(Self {
            latest_release: latest("release"),
            latest_snapshot: latest("snapshot"),
            versions,
        })
    }

    /// Fallback entry for the pinned native Rust engine if offline before first manifest fetch.
    pub fn native_fallback() -> Self {
        Self {
            latest_release: horizon_core::VANILLA_VERSION.to_owned(),
            latest_snapshot: String::new(),
            versions: vec![VersionEntry {
                id: horizon_core::VANILLA_VERSION.to_owned(),
                kind: VersionKind::Release,
                url: String::new(),
                sha1: String::new(),
                released: "2026-09-15".to_owned(),
            }],
        }
    }

    pub fn find(&self, id: &str) -> Option<&VersionEntry> {
        self.versions.iter().find(|v| v.id == id)
    }

    pub fn filtered<'a>(
        &'a self,
        home: &Path,
        query: &str,
        snapshots: bool,
        historical: bool,
        downloaded_only: bool,
    ) -> Vec<&'a VersionEntry> {
        let q = query.trim().to_ascii_lowercase();
        let mut out: Vec<&VersionEntry> = self
            .versions
            .iter()
            .filter(|v| {
                if !q.is_empty() && !v.id.to_ascii_lowercase().contains(&q) {
                    return false;
                }
                if downloaded_only && !is_version_downloaded(home, &v.id) {
                    return false;
                }
                if v.is_native_engine() {
                    return true;
                }
                match v.kind {
                    VersionKind::Release => true,
                    VersionKind::Snapshot => snapshots || !q.is_empty() || downloaded_only,
                    VersionKind::OldBeta | VersionKind::OldAlpha => {
                        historical || !q.is_empty() || downloaded_only
                    }
                }
            })
            .collect();
        // Keep the native 26.3 engine pinned first when unfiltered so new players find it immediately.
        if q.is_empty()
            && let Some(pos) = out.iter().position(|v| v.is_native_engine())
        {
            let native = out.remove(pos);
            out.insert(0, native);
        }
        out
    }
}

pub const NATIVE_ENGINE_VERSION: &str = horizon_core::VANILLA_VERSION;

pub fn is_native_engine(id: &str) -> bool {
    id == NATIVE_ENGINE_VERSION
}

pub fn safe_version_id(id: &str) -> Result<&str> {
    if id.is_empty()
        || id.len() > 96
        || id.starts_with('.')
        || id.contains(['/', '\\', ':', '\0'])
        || id.chars().any(char::is_control)
    {
        return Err("Invalid Minecraft version id".into());
    }
    let path = Path::new(id);
    if path.components().count() != 1 || !matches!(path.components().next(), Some(Component::Normal(_))) {
        return Err("Invalid Minecraft version id".into());
    }
    Ok(id)
}

fn manifest_cache_path(home: &Path) -> PathBuf {
    home.join("minecraft").join("version_manifest_v2.json")
}

pub fn load_cached(home: &Path) -> Option<VersionCatalog> {
    let text = fs::read_to_string(manifest_cache_path(home)).ok()?;
    VersionCatalog::parse(&text).ok()
}

pub fn fetch_or_cached(home: &Path, force_refresh: bool) -> Result<VersionCatalog> {
    let cache = manifest_cache_path(home);
    if !force_refresh && let Some(cached) = load_cached(home) {
        return Ok(cached);
    }
    match metadata_bytes(MANIFEST_URL)
        .and_then(|bytes| String::from_utf8(bytes).map_err(|e| e.to_string().into()))
        .and_then(|text| VersionCatalog::parse(&text).map(|cat| (cat, text)))
    {
        Ok((cat, text)) => {
            if let Some(parent) = cache.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let partial = cache.with_extension("partial");
            if fs::write(&partial, text).is_ok() {
                let _ = fs::rename(&partial, &cache);
            }
            Ok(cat)
        }
        Err(err) => {
            if let Some(cached) = load_cached(home) {
                Ok(cached)
            } else {
                Err(err)
            }
        }
    }
}

pub fn is_version_downloaded(home: &Path, id: &str) -> bool {
    if is_native_engine(id) {
        return crate::official_install::ready(home);
    }
    let Ok(safe) = safe_version_id(id) else {
        return false;
    };
    let dir = home.join("minecraft/versions").join(safe);
    dir.join(".downloaded").is_file() && dir.join(format!("{safe}.jar")).is_file()
}

pub fn asset_pack_filename(id: &str) -> String {
    let safe: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("mc-{safe}-assets.zip")
}

pub fn has_asset_pack(game_home: &Path, id: &str) -> bool {
    if is_native_engine(id) {
        return false;
    }
    game_home
        .join("resourcepacks")
        .join(asset_pack_filename(id))
        .is_file()
}

pub fn is_asset_pack_enabled(game_home: &Path, id: &str) -> bool {
    if is_native_engine(id) {
        return false;
    }
    let pack_id = format!("file/{}", asset_pack_filename(id));
    let settings = crate::settings::Settings::load(&game_home.join("options.txt"));
    settings.resource_packs.iter().any(|p| p == &pack_id)
}

pub fn set_asset_pack_enabled(game_home: &Path, id: &str, enable: bool) -> Result<bool> {
    if is_native_engine(id) {
        return Ok(false);
    }
    let pack_file = asset_pack_filename(id);
    let pack_path = game_home.join("resourcepacks").join(&pack_file);
    if enable && !pack_path.is_file() {
        return Err(format!("Asset pack for Minecraft {id} is not built yet.").into());
    }
    let _ = fs::create_dir_all(game_home);
    let options_path = game_home.join("options.txt");
    let mut settings = crate::settings::Settings::load(&options_path);
    let target_entry = format!("file/{pack_file}");
    // Replace any previously active version-asset pack so selected version packs don't stack unintentionally.
    settings
        .resource_packs
        .retain(|entry| !(entry.starts_with("file/mc-") && entry.ends_with("-assets.zip")));
    if enable {
        if !settings.resource_packs.iter().any(|e| e == "vanilla") {
            settings.resource_packs.insert(0, "vanilla".into());
        }
        settings.resource_packs.push(target_entry);
    }
    settings.save(&options_path);
    Ok(enable)
}

pub fn delete_downloaded_version(home: &Path, game_home: &Path, id: &str) -> Result<()> {
    if is_native_engine(id) {
        return Err("Cannot delete active native 26.3 engine from here.".into());
    }
    let safe = safe_version_id(id)?;
    let _ = set_asset_pack_enabled(game_home, safe, false);
    let pack = game_home
        .join("resourcepacks")
        .join(asset_pack_filename(safe));
    if pack.is_file() {
        let _ = fs::remove_file(pack);
    }
    let ver_dir = home.join("minecraft/versions").join(safe);
    if ver_dir.is_dir() {
        fs::remove_dir_all(ver_dir)?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VersionDownloadStage {
    #[default]
    Metadata,
    Download,
    Extract,
    Pack,
    Finalize,
}

impl VersionDownloadStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Metadata => "Fetching version metadata",
            Self::Download => "Downloading JAR & assets from Mojang",
            Self::Extract => "Extracting & verifying files",
            Self::Pack => "Building optional resource pack",
            Self::Finalize => "Finalizing version files",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct VersionDownloadProgress {
    pub stage: VersionDownloadStage,
    pub done: u64,
    pub total: u64,
}

fn relative_asset_path(name: &str) -> Result<&Path> {
    let path = Path::new(name);
    if path.components().any(|c| !matches!(c, Component::Normal(_))) || name.contains('\\') {
        return Err("Unsafe asset path".into());
    }
    Ok(path)
}

pub fn download_version(
    home: &Path,
    game_home: &Path,
    entry: &VersionEntry,
    paused: &AtomicBool,
    cancelled: &AtomicBool,
    progress: impl Fn(VersionDownloadProgress) + Sync,
) -> Result<()> {
    if entry.is_native_engine() {
        return install_with_controls(home, paused, cancelled, |p| {
            let stage = match p.stage {
                InstallStage::Metadata => VersionDownloadStage::Metadata,
                InstallStage::Download => VersionDownloadStage::Download,
                InstallStage::Extract | InstallStage::WorldData => VersionDownloadStage::Extract,
                InstallStage::Controls => VersionDownloadStage::Pack,
                InstallStage::Finalize => VersionDownloadStage::Finalize,
            };
            progress(VersionDownloadProgress {
                stage,
                done: p.done,
                total: p.total,
            });
        });
    }

    let id = safe_version_id(&entry.id)?;
    let report = |stage, done, total| {
        progress(VersionDownloadProgress { stage, done, total });
    };
    report(VersionDownloadStage::Metadata, 0, 0);

    let mc_dir = home.join("minecraft");
    let ver_dir = mc_dir.join("versions").join(id);
    fs::create_dir_all(&ver_dir)?;

    let json_path = ver_dir.join(format!("{id}.json"));
    let manifest_bytes = if json_path.is_file()
        && fs::File::open(&json_path)
            .ok()
            .and_then(|f| hash(f).ok())
            .is_some_and(|h| h == entry.sha1)
    {
        fs::read(&json_path)?
    } else {
        let bytes = metadata_bytes(&entry.url)?;
        if hash(bytes.as_slice())? != entry.sha1 {
            return Err(format!("Checksum mismatch for Minecraft {id} metadata").into());
        }
        let partial = json_path.with_extension("partial");
        fs::write(&partial, &bytes)?;
        fs::rename(&partial, &json_path)?;
        bytes
    };

    let manifest: Value = serde_json::from_slice(&manifest_bytes)?;
    let client_dl = &manifest["downloads"]["client"];
    let jar_path = ver_dir.join(format!("{id}.jar"));
    let client = Download::from(client_dl, jar_path.clone())?;

    let asset_index_meta = &manifest["assetIndex"];
    let asset_index_id = asset_index_meta["id"]
        .as_str()
        .filter(|s| safe_version_id(s).is_ok())
        .unwrap_or("legacy");
    let index_path = mc_dir
        .join("assets/indexes")
        .join(format!("{asset_index_id}.json"));

    let mut files = vec![client];
    let mut asset_objects: Vec<(String, PathBuf)> = Vec::new();
    if !asset_index_meta.is_null() && asset_index_meta["url"].is_string() {
        let index_dl = Download::from(asset_index_meta, index_path.clone())?;
        index_dl.get_with_controls(Some(paused), Some(cancelled), &|_| {})?;
        let index_json: Value = serde_json::from_reader(fs::File::open(&index_path)?)?;
        if let Some(objects) = index_json["objects"].as_object() {
            let mut seen = HashSet::new();
            for (name, obj) in objects {
                if relative_asset_path(name).is_err() {
                    continue;
                }
                let Some(checksum) = obj["hash"]
                    .as_str()
                    .filter(|h| h.len() == 40 && h.bytes().all(|c| c.is_ascii_hexdigit()))
                else {
                    continue;
                };
                let obj_path = mc_dir
                    .join("assets/objects")
                    .join(&checksum[..2])
                    .join(checksum);
                asset_objects.push((name.clone(), obj_path.clone()));
                if seen.insert(checksum.to_owned()) {
                    let dl_val = serde_json::json!({
                        "url": format!("https://resources.download.minecraft.net/{}/{checksum}", &checksum[..2]),
                        "sha1": checksum,
                        "size": obj["size"]
                    });
                    if let Ok(dl) = Download::from(&dl_val, obj_path) {
                        files.push(dl);
                    }
                }
            }
        }
    }

    let total: u64 = files.iter().map(|f| f.size).sum();
    report(VersionDownloadStage::Download, 0, total);
    let next = AtomicUsize::new(0);
    let done = AtomicU64::new(0);
    let error = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| loop {
                if cancelled.load(Ordering::Relaxed) || error.lock().unwrap().is_some() {
                    break;
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(file) = files.get(i) else { break };
                if let Err(e) = file.get_with_controls(Some(paused), Some(cancelled), &|bytes| {
                    let cur = done.fetch_add(bytes, Ordering::Relaxed) + bytes;
                    report(VersionDownloadStage::Download, cur.min(total), total);
                }) {
                    *error.lock().unwrap() = Some(e.to_string());
                    break;
                }
            });
        }
    });
    if cancelled.load(Ordering::Relaxed) {
        return Err("Download cancelled".into());
    }
    if let Some(err) = error.into_inner().unwrap() {
        return Err(err.into());
    }

    report(VersionDownloadStage::Pack, 0, 0);
    build_version_asset_pack(id, &jar_path, &asset_objects, game_home)?;

    report(VersionDownloadStage::Finalize, 0, 0);
    let marker = ver_dir.join(".downloaded");
    let meta = serde_json::json!({
        "id": id,
        "kind": entry.kind.label(),
        "released": entry.released,
        "pack": asset_pack_filename(id),
    });
    fs::write(marker, serde_json::to_vec_pretty(&meta)?)?;
    Ok(())
}

/// Builds a resource pack ZIP (`resourcepacks/mc-<id>-assets.zip`) from the downloaded
/// client JAR and Mojang asset objects so textures/sounds can optionally be previewed in 26.3.
pub fn build_version_asset_pack(
    id: &str,
    jar_path: &Path,
    asset_objects: &[(String, PathBuf)],
    game_home: &Path,
) -> Result<PathBuf> {
    let packs_dir = game_home.join("resourcepacks");
    fs::create_dir_all(&packs_dir)?;
    let target = packs_dir.join(asset_pack_filename(id));
    let partial = target.with_extension("zip.partial");

    let write_res = (|| -> Result<()> {
        let out_file = fs::File::create(&partial)?;
        let mut out = zip::ZipWriter::new(out_file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut written: HashSet<String> = HashSet::new();

        let mcmeta = serde_json::json!({
            "pack": {
                "pack_format": horizon_core::version::RESOURCE_PACK_FORMAT.0,
                "supported_formats": [1, 128],
                "description": format!("Minecraft {id} Assets (Creeper Launcher)")
            }
        });
        out.start_file("pack.mcmeta", opts)?;
        out.write_all(&serde_json::to_vec_pretty(&mcmeta)?)?;
        written.insert("pack.mcmeta".into());

        // Write asset-index objects first (real panoramas, sounds, music, lang, icons, legacy textures)
        // so dummy 1x1 stubs inside client.jar cannot overwrite real Mojang assets.
        let mut dedup: HashMap<&str, &Path> = HashMap::new();
        for (rel, path) in asset_objects {
            dedup.entry(rel.as_str()).or_insert(path.as_path());
        }
        for (rel, obj_path) in dedup {
            let zip_path = if rel.starts_with("minecraft/") || rel.starts_with("realms/") {
                format!("assets/{rel}")
            } else {
                format!("assets/minecraft/{rel}")
            };
            if zip_path.contains("..") || !written.insert(zip_path.clone()) {
                continue;
            }
            if let Ok(bytes) = fs::read(obj_path) {
                out.start_file(&zip_path, opts)?;
                out.write_all(&bytes)?;
            }
        }

        if let Ok(jar_file) = fs::File::open(jar_path)
            && let Ok(mut jar) = zip::ZipArchive::new(jar_file)
        {
            let mut legacy_aliases: Vec<(String, Vec<u8>)> = Vec::new();
            for i in 0..jar.len() {
                let Ok(entry) = jar.by_index(i) else {
                    continue;
                };
                if entry.is_dir() {
                    continue;
                }
                let entry_size = entry.size();
                let Ok(name) = entry.name().map(|c| c.into_owned()) else {
                    continue;
                };
                // Skip dummy 69-byte 1x1 panorama placeholders inside modern client.jar archives.
                if name.starts_with("assets/minecraft/textures/gui/title/background/panorama_")
                    && entry_size < 1024
                {
                    continue;
                }
                let include = name == "pack.png"
                    || name.starts_with("assets/minecraft/textures/")
                    || name.starts_with("assets/minecraft/sounds/")
                    || name.starts_with("assets/minecraft/lang/");
                if !include || name.contains("..") || !written.insert(name.clone()) {
                    continue;
                }
                let mut buf = Vec::new();
                if entry.take(16 * 1024 * 1024).read_to_end(&mut buf).is_ok() {
                    out.start_file(&name, opts)?;
                    out.write_all(&buf)?;
                    if let Some(rest) = name.strip_prefix("assets/minecraft/textures/blocks/") {
                        legacy_aliases.push((format!("assets/minecraft/textures/block/{rest}"), buf));
                    } else if let Some(rest) = name.strip_prefix("assets/minecraft/textures/items/") {
                        legacy_aliases.push((format!("assets/minecraft/textures/item/{rest}"), buf));
                    }
                }
            }
            for (alias, buf) in legacy_aliases {
                if written.insert(alias.clone()) {
                    out.start_file(&alias, opts)?;
                    out.write_all(&buf)?;
                }
            }
        }

        out.finish()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&partial);
        return Err(err);
    }
    fs::rename(&partial, &target)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_MANIFEST: &str = r#"{
      "latest": {"release": "26.3", "snapshot": "26w10a"},
      "versions": [
        {"id": "26w10a", "type": "snapshot", "url": "https://piston-meta.mojang.com/v1/packages/a/26w10a.json", "sha1": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "releaseTime": "2026-09-10T12:00:00+00:00"},
        {"id": "1.21.4", "type": "release", "url": "https://piston-meta.mojang.com/v1/packages/b/1.21.4.json", "sha1": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", "releaseTime": "2024-12-03T10:12:57+00:00"},
        {"id": "26.3", "type": "release", "url": "https://piston-meta.mojang.com/v1/packages/c/26.3.json", "sha1": "cccccccccccccccccccccccccccccccccccccccc", "releaseTime": "2026-09-15T11:20:48+00:00"},
        {"id": "b1.7.3", "type": "old_beta", "url": "https://piston-meta.mojang.com/v1/packages/d/b1.7.3.json", "sha1": "dddddddddddddddddddddddddddddddddddddddd", "releaseTime": "2011-07-07T22:00:00+00:00"},
        {"id": "rd-132211", "type": "old_alpha", "url": "https://piston-meta.mojang.com/v1/packages/e/rd-132211.json", "sha1": "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee", "releaseTime": "2009-05-13T20:11:00+00:00"},
        {"id": "../evil", "type": "release", "url": "https://piston-meta.mojang.com/v1/packages/f/evil.json", "sha1": "ffffffffffffffffffffffffffffffffffffffff"},
        {"id": "1.0.0", "type": "release", "url": "https://evil.example.com/1.0.0.json", "sha1": "1111111111111111111111111111111111111111"}
      ]
    }"#;

    #[test]
    fn parses_old_to_latest_and_rejects_unsafe_entries() {
        let cat = VersionCatalog::parse(SAMPLE_MANIFEST).unwrap();
        assert_eq!(cat.latest_release, "26.3");
        assert_eq!(cat.latest_snapshot, "26w10a");
        assert_eq!(cat.versions.len(), 5);
        assert!(cat.find("../evil").is_none());
        assert!(cat.find("1.0.0").is_none());
        assert_eq!(cat.find("b1.7.3").unwrap().kind, VersionKind::OldBeta);
        assert_eq!(cat.find("rd-132211").unwrap().kind, VersionKind::OldAlpha);
    }

    #[test]
    fn filtered_pins_native_engine_first_and_filters_historical_and_snapshots() {
        let dir = std::env::temp_dir().join(format!("creeper-ver-cat-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cat = VersionCatalog::parse(SAMPLE_MANIFEST).unwrap();

        let releases: Vec<_> = cat
            .filtered(&dir, "", false, false, false)
            .into_iter()
            .map(|v| v.id.as_str())
            .collect();
        assert_eq!(releases, ["26.3", "1.21.4"]);

        let all_types: Vec<_> = cat
            .filtered(&dir, "", true, true, false)
            .into_iter()
            .map(|v| v.id.as_str())
            .collect();
        assert_eq!(all_types, ["26.3", "26w10a", "1.21.4", "b1.7.3", "rd-132211"]);

        let searched: Vec<_> = cat
            .filtered(&dir, "b1.7", false, false, false)
            .into_iter()
            .map(|v| v.id.as_str())
            .collect();
        assert_eq!(searched, ["b1.7.3"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn builds_version_asset_pack_and_toggles_options_txt() {
        let dir = std::env::temp_dir().join(format!("creeper-ver-pack-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let game = dir.join("game");
        fs::create_dir_all(&game).unwrap();

        let jar_path = dir.join("1.8.9.jar");
        {
            let mut zw = zip::ZipWriter::new(fs::File::create(&jar_path).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("assets/minecraft/textures/blocks/stone.png", opts)
                .unwrap();
            zw.write_all(b"png-bytes").unwrap();
            zw.finish().unwrap();
        }
        let obj_path = dir.join("obj_sound");
        fs::write(&obj_path, b"ogg-bytes").unwrap();

        let pack_path = build_version_asset_pack(
            "1.8.9",
            &jar_path,
            &[("minecraft/sounds/click.ogg".into(), obj_path)],
            &game,
        )
        .unwrap();
        assert!(pack_path.is_file());

        let zf = zip::ZipArchive::new(fs::File::open(&pack_path).unwrap()).unwrap();
        let names: Vec<String> = zf
            .file_names()
            .filter_map(|r| r.ok())
            .map(|c| c.into_owned())
            .collect();
        assert!(names.iter().any(|n| n == "pack.mcmeta"));
        assert!(names.iter().any(|n| n == "assets/minecraft/textures/blocks/stone.png"));
        assert!(names.iter().any(|n| n == "assets/minecraft/textures/block/stone.png"));
        assert!(names.iter().any(|n| n == "assets/minecraft/sounds/click.ogg"));

        assert!(!is_asset_pack_enabled(&game, "1.8.9"));
        set_asset_pack_enabled(&game, "1.8.9", true).unwrap();
        assert!(is_asset_pack_enabled(&game, "1.8.9"));
        set_asset_pack_enabled(&game, "1.8.9", false).unwrap();
        assert!(!is_asset_pack_enabled(&game, "1.8.9"));

        let _ = fs::remove_dir_all(&dir);
    }
}
