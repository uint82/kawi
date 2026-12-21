#!/usr/bin/env bash
set -euo pipefail

readonly WIT_PATH='crates/kawi-plugin-sdk/wit/plugin.wit'
readonly METADATA_PATH='crates/kawi-plugin-sdk/wit/plugin.metadata.toml'
readonly SDK_MANIFEST_PATH='crates/kawi-plugin-sdk/Cargo.toml'
readonly RELEASE_TAG_PATTERN='kawi-plugin-sdk-v*'
readonly WIT_PACKAGE_PREFIX='kawi:plugin@'
readonly WIT_DECLARATION_PATTERN="^[[:space:]]*package[[:space:]]+${WIT_PACKAGE_PREFIX}([^;[:space:]]+);"
readonly SEMVER_PATTERN='^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$'

fail() {
    printf 'contract version check: %s\n' "$1" >&2
    exit 1
}

is_semver() {
    [[ $1 =~ $SEMVER_PATTERN ]]
}

parse_wit_package_version() {
    local source=$1
    local declaration version
    if ! declaration=$(grep -m 1 -E "^[[:space:]]*package[[:space:]]+${WIT_PACKAGE_PREFIX}"); then
        fail "$source has no kawi:plugin package declaration"
    fi
    if [[ ! $declaration =~ $WIT_DECLARATION_PATTERN ]]; then
        fail "$source has a malformed kawi:plugin package declaration"
    fi
    version=${BASH_REMATCH[1]}
    if ! is_semver "$version"; then
        fail "$source has a malformed package version '$version'"
    fi
    printf '%s\n' "$version"
}

parse_sdk_crate_version() {
    local source=$1
    local version
    version=$(awk '
        /^[[:space:]]*\[/ {
            section = $0
            gsub(/[[:space:]]/, "", section)
            next
        }
        section == "[package]" && /^[[:space:]]*version[[:space:]]*=[[:space:]]*"[^"]+"/ {
            line = $0
            sub(/^[^"]*"/, "", line)
            sub(/".*$/, "", line)
            print line
            exit
        }
    ')
    if [[ -z $version ]] || ! is_semver "$version"; then
        fail "$source has a malformed crate version '${version:-<missing>}'"
    fi
    printf '%s\n' "$version"
}

read_ref_file() {
    local ref=$1 path=$2
    if ! git show "$ref:$path" 2>/dev/null; then
        fail "missing or unreadable file '$path' at $ref"
    fi
}

read_ref_wit_version() {
    local ref=$1 content
    content=$(read_ref_file "$ref" "$WIT_PATH")
    parse_wit_package_version "$ref:$WIT_PATH" <<< "$content"
}

read_ref_sdk_version() {
    local ref=$1 content
    content=$(read_ref_file "$ref" "$SDK_MANIFEST_PATH")
    parse_sdk_crate_version "$ref:$SDK_MANIFEST_PATH" <<< "$content"
}

require_current_files() {
    local path
    for path in "$WIT_PATH" "$METADATA_PATH" "$SDK_MANIFEST_PATH"; do
        if [[ ! -r $path ]]; then
            fail "missing or unreadable current file: $path"
        fi
    done
}

resolve_base_commit() {
    local base=${CONTRACT_BASE:-}
    if [[ -z $base ]]; then
        fail 'CONTRACT_BASE must name the change base commit'
    fi
    if ! git rev-parse --verify --quiet "${base}^{commit}" >/dev/null; then
        fail "CONTRACT_BASE is not a commit: $base"
    fi
    printf '%s\n' "$base"
}

find_latest_release_tag() {
    local tags first
    if ! tags=$(git tag --merged HEAD --list "$RELEASE_TAG_PATTERN" --sort=-version:refname); then
        fail 'could not list reachable release tags'
    fi
    if [[ -z $tags ]]; then
        fail "no reachable $RELEASE_TAG_PATTERN tag"
    fi
    IFS= read -r first <<< "$tags"
    printf '%s\n' "$first"
}

contract_differs_from() {
    local ref=$1 status=0
    git diff --quiet "$ref" -- "$WIT_PATH" "$METADATA_PATH" || status=$?
    case $status in
        0) return 1 ;;
        1) return 0 ;;
        *) fail "could not compare contract sources with $ref" ;;
    esac
}

next_experimental_wit_version() {
    local released=$1 major minor patch
    IFS=. read -r major minor patch <<< "$released"
    printf '0.%d.0\n' "$((minor + 1))"
}

has_sdk_minor_or_major_bump() {
    local released=$1 current=$2
    local released_major released_minor released_patch
    local current_major current_minor current_patch
    IFS=. read -r released_major released_minor released_patch <<< "$released"
    IFS=. read -r current_major current_minor current_patch <<< "$current"
    ((current_major > released_major || (current_major == released_major && current_minor > released_minor)))
}

check_wit_bump() {
    local release_tag=$1 released=$2 current=$3 expected
    expected=$(next_experimental_wit_version "$released")
    if [[ $current != "$expected" ]]; then
        fail "contract sources changed since $release_tag: WIT package version must be $expected (released $released), got $current"
    fi
}

check_sdk_bump() {
    local release_tag=$1 released=$2 current=$3
    if ! has_sdk_minor_or_major_bump "$released" "$current"; then
        fail "contract sources changed since $release_tag: SDK version $current must have a higher minor (or major) than $released"
    fi
}

check_base_version() {
    local base=$1 current_wit=$2 base_wit
    if ! contract_differs_from "$base"; then
        return
    fi
    base_wit=$(read_ref_wit_version "$base")
    if [[ $current_wit == "$base_wit" ]]; then
        fail "contract sources changed since $base: WIT package version $current_wit must differ from base"
    fi
}

main() {
    local base release_tag current_wit_version current_sdk_version
    local released_wit_version released_sdk_version

    cd "$(git rev-parse --show-toplevel)"
    require_current_files
    base=$(resolve_base_commit)
    current_wit_version=$(parse_wit_package_version "$WIT_PATH" < "$WIT_PATH")
    current_sdk_version=$(parse_sdk_crate_version "$SDK_MANIFEST_PATH" < "$SDK_MANIFEST_PATH")
    release_tag=$(find_latest_release_tag)
    released_wit_version=$(read_ref_wit_version "$release_tag")
    read_ref_file "$release_tag" "$METADATA_PATH" >/dev/null
    released_sdk_version=$(read_ref_sdk_version "$release_tag")

    if contract_differs_from "$release_tag"; then
        check_wit_bump "$release_tag" "$released_wit_version" "$current_wit_version"
        check_sdk_bump "$release_tag" "$released_sdk_version" "$current_sdk_version"
    fi
    check_base_version "$base" "$current_wit_version"
    printf 'contract version check passed\n'
}

main "$@"
