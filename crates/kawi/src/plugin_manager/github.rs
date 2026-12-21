use std::path::Path;

use kawi_plugin::{validate_component_path, PluginManifest};
use serde::Deserialize;

use super::http::{encode_path_segment, HttpClient};
use super::source::PluginSpec;

const API_ROOT: &str = "https://api.github.com";
const RAW_ROOT: &str = "https://raw.githubusercontent.com";
const GITHUB_ROOT: &str = "https://github.com";
const MANIFEST_FILE: &str = "plugin.toml";
const MAX_MANIFEST_BYTES: usize = 1024 * 1024;
const MAX_COMPONENT_BYTES: usize = 128 * 1024 * 1024;
const MAX_RELEASES: usize = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedRelease {
    pub(crate) tag: String,
    pub(crate) commit: String,
    pub(crate) signer: String,
    pub(crate) author: String,
    pub(crate) manifest: String,
    pub(crate) component: String,
    pub(crate) asset_url: String,
}

pub(crate) trait ReleaseClient {
    fn resolve(&self, spec: &PluginSpec) -> Result<ResolvedRelease, String>;
    fn download(&self, release: &ResolvedRelease) -> Result<Vec<u8>, String>;
}

pub(crate) struct GithubClient {
    http: HttpClient,
}

impl GithubClient {
    pub(crate) fn new() -> Self {
        Self {
            http: HttpClient::new(),
        }
    }

    fn release(&self, spec: &PluginSpec) -> Result<ReleaseInfo, String> {
        let Some(reference) = spec.reference.as_deref() else {
            return self.latest_release(spec);
        };
        if let Some(release) = self.release_by_tag(spec, reference)? {
            return Ok(release);
        }
        let commit = self.resolve_commit(spec, reference)?;
        self.release_for_commit(spec, &commit)
    }

    fn latest_release(&self, spec: &PluginSpec) -> Result<ReleaseInfo, String> {
        let url = format!(
            "{API_ROOT}/repos/{}/{}/releases/latest",
            spec.owner, spec.repo
        );
        let release: ApiRelease = self.http.get_json(&url, MAX_MANIFEST_BYTES)?;
        self.finish_release(spec, release)
    }

    fn release_by_tag(&self, spec: &PluginSpec, tag: &str) -> Result<Option<ReleaseInfo>, String> {
        let url = format!(
            "{API_ROOT}/repos/{}/{}/releases/tags/{}",
            spec.owner,
            spec.repo,
            encode_path_segment(tag)
        );
        match self
            .http
            .get_optional_json::<ApiRelease>(&url, MAX_MANIFEST_BYTES)?
        {
            Some(release) => self.finish_release(spec, release).map(Some),
            None => Ok(None),
        }
    }

    fn release_for_commit(&self, spec: &PluginSpec, commit: &str) -> Result<ReleaseInfo, String> {
        let url = format!(
            "{API_ROOT}/repos/{}/{}/releases?per_page={MAX_RELEASES}",
            spec.owner, spec.repo
        );
        let releases: Vec<ApiRelease> = self.http.get_json(&url, MAX_MANIFEST_BYTES)?;
        for release in releases {
            if release.target_commitish == commit {
                return self.finish_release(spec, release);
            }
            let Ok(tag_commit) = self.resolve_commit(spec, &release.tag_name) else {
                continue;
            };
            if tag_commit == commit {
                return self.finish_release(spec, release);
            }
        }
        Err(format!(
            "no release found for {} at commit {commit}",
            spec.source()
        ))
    }

    fn finish_release(
        &self,
        spec: &PluginSpec,
        release: ApiRelease,
    ) -> Result<ReleaseInfo, String> {
        let signed = self.verify_release_tag(spec, &release.tag_name)?;
        let author = release
            .author
            .map(|author| author.login)
            .filter(|login| !login.is_empty())
            .unwrap_or_else(|| spec.owner.clone());
        Ok(ReleaseInfo {
            tag: release.tag_name,
            commit: signed.commit,
            signer: signed.signer,
            author,
            assets: release
                .assets
                .into_iter()
                .map(|asset| ReleaseAsset {
                    name: asset.name,
                    url: asset.browser_download_url,
                })
                .collect(),
        })
    }

    fn verify_release_tag(&self, spec: &PluginSpec, tag: &str) -> Result<VerifiedTag, String> {
        let url = format!(
            "{API_ROOT}/repos/{}/{}/git/ref/tags/{}",
            spec.owner,
            spec.repo,
            encode_ref_path(tag)
        );
        let reference: ApiRef = self.http.get_json(&url, MAX_MANIFEST_BYTES)?;
        let tag_sha = tag_object_sha(tag, &reference)?;
        let url = format!(
            "{API_ROOT}/repos/{}/{}/git/tags/{tag_sha}",
            spec.owner, spec.repo
        );
        let tag_object: ApiTag = self.http.get_json(&url, MAX_MANIFEST_BYTES)?;
        validate_signed_tag(tag, tag_object)
    }

    fn resolve_commit(&self, spec: &PluginSpec, reference: &str) -> Result<String, String> {
        let url = format!(
            "{API_ROOT}/repos/{}/{}/commits/{}",
            spec.owner,
            spec.repo,
            encode_path_segment(reference)
        );
        let commit: ApiCommit = self.http.get_json(&url, MAX_MANIFEST_BYTES)?;
        Ok(commit.sha)
    }

    fn manifest(&self, spec: &PluginSpec, commit: &str) -> Result<String, String> {
        let url = format!(
            "{RAW_ROOT}/{}/{}/{commit}/{MANIFEST_FILE}",
            spec.owner, spec.repo
        );
        self.http.get_text(&url, MAX_MANIFEST_BYTES)
    }

    fn asset_url(&self, release: &ReleaseInfo, component: &str) -> Result<String, String> {
        validate_component_path(component)?;
        let name = Path::new(component)
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| "component must name a file".to_string())?;
        let asset = release
            .assets
            .iter()
            .find(|asset| asset.name == name)
            .ok_or_else(|| {
                let names = release
                    .assets
                    .iter()
                    .map(|asset| asset.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "release {} has no asset {name}; assets: {names}",
                    release.tag
                )
            })?;
        if !asset.url.starts_with(&format!("{GITHUB_ROOT}/")) {
            return Err("release asset URL is not on github.com".to_string());
        }
        Ok(asset.url.clone())
    }
}

impl ReleaseClient for GithubClient {
    fn resolve(&self, spec: &PluginSpec) -> Result<ResolvedRelease, String> {
        let release = self.release(spec)?;
        let manifest = self.manifest(spec, &release.commit)?;
        let parsed: PluginManifest = toml::from_str(&manifest)
            .map_err(|error| format!("invalid plugin manifest: {error}"))?;
        let component = parsed
            .component
            .as_deref()
            .ok_or_else(|| "wasm plugin manifest requires component".to_string())?;
        let asset_url = self.asset_url(&release, component)?;
        Ok(ResolvedRelease {
            tag: release.tag,
            commit: release.commit,
            signer: release.signer,
            author: release.author,
            manifest,
            component: component.to_string(),
            asset_url,
        })
    }

    fn download(&self, release: &ResolvedRelease) -> Result<Vec<u8>, String> {
        self.http.get_bytes(&release.asset_url, MAX_COMPONENT_BYTES)
    }
}

#[derive(Debug)]
struct ReleaseInfo {
    tag: String,
    commit: String,
    signer: String,
    author: String,
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug)]
struct VerifiedTag {
    commit: String,
    signer: String,
}

#[derive(Debug)]
struct ReleaseAsset {
    name: String,
    url: String,
}

#[derive(Debug, Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    target_commitish: String,
    #[serde(default)]
    author: Option<ApiAuthor>,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Debug, Deserialize)]
struct ApiAuthor {
    login: String,
}

#[derive(Debug, Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct ApiCommit {
    sha: String,
}

#[derive(Debug, Deserialize)]
struct ApiRef {
    object: ApiGitObject,
}

#[derive(Debug, Deserialize)]
struct ApiGitObject {
    #[serde(rename = "type")]
    kind: String,
    sha: String,
}

#[derive(Debug, Deserialize)]
struct ApiTag {
    tag: String,
    #[serde(default)]
    tagger: Option<ApiTagger>,
    object: ApiGitObject,
    verification: ApiVerification,
}

#[derive(Debug, Deserialize)]
struct ApiTagger {
    name: String,
    email: String,
}

#[derive(Debug, Deserialize)]
struct ApiVerification {
    verified: bool,
    reason: String,
}

fn tag_object_sha(tag: &str, reference: &ApiRef) -> Result<String, String> {
    if reference.object.kind != "tag" {
        return Err(format!("release tag {tag} is not a signed annotated tag"));
    }
    Ok(reference.object.sha.clone())
}

fn validate_signed_tag(tag: &str, tag_object: ApiTag) -> Result<VerifiedTag, String> {
    if tag_object.tag != tag {
        return Err(format!(
            "release tag object names {} instead of {tag}",
            tag_object.tag
        ));
    }
    if tag_object.object.kind != "commit" {
        return Err(format!("release tag {tag} does not point to a commit"));
    }
    if !tag_object.verification.verified || tag_object.verification.reason != "valid" {
        return Err(format!(
            "release tag {tag} is not signed with a verified key ({})",
            tag_object.verification.reason
        ));
    }
    let Some(tagger) = tag_object.tagger else {
        return Err(format!("release tag {tag} has no tagger identity"));
    };
    let name = tagger.name.trim();
    let email = tagger.email.trim();
    if name.is_empty() || email.is_empty() {
        return Err(format!("release tag {tag} has no tagger identity"));
    }
    Ok(VerifiedTag {
        commit: tag_object.object.sha,
        signer: format!("{name} <{email}>"),
    })
}

fn encode_ref_path(value: &str) -> String {
    value
        .split('/')
        .map(encode_path_segment)
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(kind: &str) -> ApiRef {
        ApiRef {
            object: ApiGitObject {
                kind: kind.to_string(),
                sha: "tag-sha".to_string(),
            },
        }
    }

    fn tag_object(verified: bool, reason: &str) -> ApiTag {
        ApiTag {
            tag: "v1.0.0".to_string(),
            tagger: Some(ApiTagger {
                name: "Owner".to_string(),
                email: "owner@example.com".to_string(),
            }),
            object: ApiGitObject {
                kind: "commit".to_string(),
                sha: "commit-sha".to_string(),
            },
            verification: ApiVerification {
                verified,
                reason: reason.to_string(),
            },
        }
    }

    #[test]
    fn accepts_an_annotated_tag_reference() {
        assert_eq!(
            tag_object_sha("v1.0.0", &reference("tag")).unwrap(),
            "tag-sha"
        );
    }

    #[test]
    fn rejects_a_lightweight_tag_reference() {
        let error = tag_object_sha("v1.0.0", &reference("commit")).unwrap_err();
        assert!(error.contains("not a signed annotated tag"));
    }

    #[test]
    fn parses_and_accepts_a_verified_tag() {
        let json = r#"{
            "tag": "v1.0.0",
            "tagger": {"name": "Owner", "email": "owner@example.com"},
            "object": {"type": "commit", "sha": "commit-sha"},
            "verification": {"verified": true, "reason": "valid"}
        }"#;
        let tag: ApiTag = serde_json::from_str(json).unwrap();
        let signed = validate_signed_tag("v1.0.0", tag).unwrap();
        assert_eq!(signed.commit, "commit-sha");
        assert_eq!(signed.signer, "Owner <owner@example.com>");
    }

    #[test]
    fn rejects_an_unsigned_tag() {
        let error = validate_signed_tag("v1.0.0", tag_object(false, "unsigned")).unwrap_err();
        assert!(error.contains("unsigned"));
    }

    #[test]
    fn rejects_a_tag_signed_with_an_unknown_key() {
        let error = validate_signed_tag("v1.0.0", tag_object(false, "unknown_key")).unwrap_err();
        assert!(error.contains("unknown_key"));
    }

    #[test]
    fn rejects_a_tag_pointing_to_a_tree() {
        let mut tag = tag_object(true, "valid");
        tag.object.kind = "tree".to_string();
        let error = validate_signed_tag("v1.0.0", tag).unwrap_err();
        assert!(error.contains("does not point to a commit"));
    }

    #[test]
    fn rejects_a_tag_object_for_another_tag() {
        let error = validate_signed_tag("v2.0.0", tag_object(true, "valid")).unwrap_err();
        assert!(error.contains("instead of v2.0.0"));
    }

    #[test]
    fn rejects_a_tag_without_a_tagger_identity() {
        let mut tag = tag_object(true, "valid");
        tag.tagger = None;
        let error = validate_signed_tag("v1.0.0", tag).unwrap_err();
        assert!(error.contains("no tagger identity"));
    }

    #[test]
    fn encodes_tag_names_with_slashes() {
        assert_eq!(encode_ref_path("release/v1.0.0"), "release/v1.0.0");
    }
}
