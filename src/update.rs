//! Mises à jour : cherchées sur GitHub quand l'utilisateur le demande, ou à l'ouverture de la fenêtre s'il l'a choisi.
//! L'installateur est vérifié par son empreinte avant d'être lancé.
use crate::server::{fetch, sha256, system32, NO_WINDOW};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::AtomicU32;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const LIST: &str = "https://api.github.com/repos/SOGA05/prisme/releases?per_page=10";
const FILES: &str = "https://github.com/SOGA05/prisme/releases/download/";
pub const PAGE: &str = "https://github.com/SOGA05/prisme/releases";
/// Au-delà, ce n'est pas un installateur de Prisme.
const MAX: u64 = 100 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub sha: String,
    pub size: u64,
}
fn number(v: &str) -> Option<[u32; 3]> {
    let n: Vec<u32> = v.trim_start_matches('v').split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    n.try_into().ok()
}
/// La version stable la plus récente de la liste, si elle dépasse `current` et peut être vérifiée.
fn newest(json: &[u8], current: &str) -> Option<Option<Release>> {
    let list: Vec<serde_json::Value> = serde_json::from_slice(json).ok()?;
    let now = number(current)?;
    let all = list.iter().filter(|r| r["draft"] == false && r["prerelease"] == false).filter_map(|r| {
        let n = number(r["tag_name"].as_str()?).filter(|n| *n > now)?;
        let version = format!("{}.{}.{}", n[0], n[1], n[2]);
        let name = format!("Prisme-{version}-installateur.exe");
        let a = r["assets"].as_array()?.iter().find(|a| a["name"] == name.as_str())?;
        let url = a["browser_download_url"].as_str().filter(|u| *u == format!("{FILES}v{version}/{name}"))?;
        let sha = a["digest"].as_str()?.strip_prefix("sha256:").filter(|s| s.len() == 64)?;
        let size = a["size"].as_u64().filter(|s| (1..=MAX).contains(s))?;
        Some((n, Release { version, url: url.into(), sha: sha.to_lowercase(), size }))
    });
    Some(all.max_by_key(|a| a.0).map(|a| a.1))
}

pub fn check() -> Result<Option<Release>, String> {
    let fail = || "La recherche a échoué. Vérifie ta connexion à Internet.".to_string();
    let o = Command::new(system32("curl.exe"))
        .args(["-fsS", "--proto", "=https", "--connect-timeout", "10", "--max-time", "20", "-A", "Prisme", LIST])
        .creation_flags(NO_WINDOW).output().map_err(|_| fail())?;
    if !o.status.success() {
        return Err(fail());
    }
    newest(&o.stdout, VERSION).ok_or_else(fail)
}

fn folder() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Prisme").join("maj")
}
/// Efface l'installateur d'une mise à jour terminée.
pub fn tidy() {
    let _ = std::fs::remove_dir_all(folder());
}
/// Prisme vient de son installateur ; la version portable se remplace à la main.
pub fn installed() -> bool {
    std::env::current_exe().is_ok_and(|p| p.with_file_name("unins000.exe").is_file())
}
/// Télécharge, vérifie puis lance l'installateur, qui ferme Prisme et le rouvre.
pub fn install(r: &Release, progress: &AtomicU32) -> Result<(), String> {
    let to = folder().join(format!("Prisme-{}-installateur.exe", r.version));
    tidy();
    std::fs::create_dir_all(folder()).map_err(|_| "Impossible d'écrire dans le dossier de Prisme.".to_string())?;
    let done = fetch(&r.url, &to, r.size, progress).and_then(|_| {
        let data = std::fs::read(&to).map_err(|_| "Le fichier téléchargé est illisible.".to_string())?;
        if sha256(&data).as_deref() != Some(&*r.sha) {
            return Err("Le fichier téléchargé n'est pas celui attendu : rien n'a été installé.".into());
        }
        // sans tâche : le lancement avec Windows reste comme l'utilisateur l'a réglé dans Prisme
        Command::new(&to).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/TASKS=", "/ouvrir=1"]).spawn().map_err(|_| "La mise à jour n'a pas pu démarrer.".to_string())?;
        Ok(())
    });
    if done.is_err() {
        tidy();
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release(v: &str) -> String {
        let name = format!("Prisme-{v}-installateur.exe");
        format!(r#"{{"tag_name":"v{v}","draft":false,"prerelease":false,"assets":[{{"name":"{name}","size":5000000,"digest":"sha256:{}","browser_download_url":"{FILES}v{v}/{name}"}}]}}"#, "AB".repeat(32))
    }
    #[test]
    fn version_la_plus_recente() {
        let list = format!("[{},{},{}]", release("0.9.0"), release("0.10.1"), release("0.2.0"));
        let r = newest(list.as_bytes(), "0.7.0").unwrap().unwrap();
        assert_eq!((r.version.as_str(), r.size, r.sha), ("0.10.1", 5_000_000, "ab".repeat(32)));
        assert_eq!(newest(list.as_bytes(), "0.10.1"), Some(None), "déjà à jour");
        assert_eq!(newest(b"[]", "0.7.0"), Some(None));
        assert_eq!(newest(b"<html>", "0.7.0"), None);
    }
    #[test]
    fn version_douteuse_ignoree() {
        let ok = release("0.9.0");
        for bad in [ok.replace("github.com/SOGA05", "exemple.com/x"), ok.replace("sha256:", "md5:"), ok.replace("\"draft\":false", "\"draft\":true"), ok.replace("\"prerelease\":false", "\"prerelease\":true"),
            ok.replace("5000000", "900000000"), ok.replace("v0.9.0\",\"draft", "v0.9.0-x\",\"draft"), ok.replace("https:", "http:")] {
            assert!(bad != ok);
            assert_eq!(newest(format!("[{bad}]").as_bytes(), "0.7.0"), Some(None), "{bad}");
        }
    }
}
