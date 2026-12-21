#!/usr/bin/env bash
set -euo pipefail

readonly CHECK_SCRIPT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/check-contract-version.sh"
readonly WIT_PATH='crates/kawi-plugin-sdk/wit/plugin.wit'
readonly METADATA_PATH='crates/kawi-plugin-sdk/wit/plugin.metadata.toml'
readonly SDK_MANIFEST_PATH='crates/kawi-plugin-sdk/Cargo.toml'
readonly RELEASE_TAG='kawi-plugin-sdk-v0.14.0'
readonly TMP_ROOT="$(mktemp -d)"
FAILURES=0
trap 'rm -rf "$TMP_ROOT"' EXIT

init_repo() {
    local dir=$1
    git -c init.defaultBranch=main init -q "$dir"
    git -C "$dir" config user.email contract-check@example.com
    git -C "$dir" config user.name "Contract Check"
    git -C "$dir" config commit.gpgsign false
    git -C "$dir" config tag.gpgsign false
}

write_wit() {
    local dir=$1 version=$2 body=${3:-'interface types {}'}
    mkdir -p "$dir/$(dirname "$WIT_PATH")"
    printf 'package kawi:plugin@%s;\n\n%s\n' "$version" "$body" > "$dir/$WIT_PATH"
}

write_metadata() {
    local dir=$1 body=${2:-'imports = []'}
    mkdir -p "$dir/$(dirname "$METADATA_PATH")"
    printf '%s\n' "$body" > "$dir/$METADATA_PATH"
}

write_sdk_manifest() {
    local dir=$1 version=$2
    mkdir -p "$dir/$(dirname "$SDK_MANIFEST_PATH")"
    printf '[package]\nname = "kawi-plugin-sdk"\nversion = "%s"\n' "$version" > "$dir/$SDK_MANIFEST_PATH"
}

commit_all() {
    local dir=$1 message=$2
    git -C "$dir" add -A
    git -C "$dir" commit -q -m "$message"
}

setup_release_repo() {
    local dir=$1
    init_repo "$dir"
    write_wit "$dir" 0.14.0
    write_metadata "$dir"
    write_sdk_manifest "$dir" 0.14.0
    commit_all "$dir" release
    git -C "$dir" tag "$RELEASE_TAG"
}

head_sha() {
    git -C "$1" rev-parse HEAD
}

run_check() {
    local dir=$1 base=$2
    (cd "$dir" && CONTRACT_BASE="$base" "$CHECK_SCRIPT")
}

expect_pass() {
    local dir=$1 base=$2 output
    if ! output=$(run_check "$dir" "$base" 2>&1); then
        printf 'expected success, got failure:\n%s\n' "$output" >&2
        return 1
    fi
}

expect_fail() {
    local dir=$1 base=$2 pattern=$3 output
    if output=$(run_check "$dir" "$base" 2>&1); then
        printf 'expected failure matching %q, got success\n' "$pattern" >&2
        return 1
    fi
    if [[ $output != *"$pattern"* ]]; then
        printf 'expected error containing %q, got:\n%s\n' "$pattern" "$output" >&2
        return 1
    fi
}

unchanged_contract_sources_pass() {
    local dir=$1 base
    setup_release_repo "$dir"
    base=$(head_sha "$dir")
    expect_pass "$dir" "$base"
}

sdk_only_patch_passes() {
    local dir=$1 base
    setup_release_repo "$dir"
    base=$(head_sha "$dir")
    write_sdk_manifest "$dir" 0.14.1
    commit_all "$dir" "sdk patch"
    expect_pass "$dir" "$base"
}

changed_wit_with_same_version_fails() {
    local dir=$1 base
    setup_release_repo "$dir"
    base=$(head_sha "$dir")
    write_wit "$dir" 0.14.0 'interface types { changed: func(); }'
    commit_all "$dir" "edit wit"
    expect_fail "$dir" "$base" "WIT package version must be 0.15.0"
}

metadata_edit_without_wit_bump_fails() {
    local dir=$1 base
    setup_release_repo "$dir"
    base=$(head_sha "$dir")
    write_metadata "$dir" 'imports = ["changed"]'
    write_sdk_manifest "$dir" 0.15.0
    commit_all "$dir" "edit metadata"
    expect_fail "$dir" "$base" "WIT package version must be 0.15.0"
}

patch_only_wit_bump_fails() {
    local dir=$1 base
    setup_release_repo "$dir"
    base=$(head_sha "$dir")
    write_wit "$dir" 0.14.1
    write_metadata "$dir" 'imports = ["changed"]'
    write_sdk_manifest "$dir" 0.15.0
    commit_all "$dir" "patch wit"
    expect_fail "$dir" "$base" "WIT package version must be 0.15.0"
}

skipped_wit_minor_bump_fails() {
    local dir=$1 base
    setup_release_repo "$dir"
    base=$(head_sha "$dir")
    write_wit "$dir" 0.16.0
    write_metadata "$dir" 'imports = ["changed"]'
    write_sdk_manifest "$dir" 0.15.0
    commit_all "$dir" "skip wit minor"
    expect_fail "$dir" "$base" "WIT package version must be 0.15.0"
}

unchanged_sdk_with_contract_edit_fails() {
    local dir=$1 base
    setup_release_repo "$dir"
    base=$(head_sha "$dir")
    write_wit "$dir" 0.15.0
    write_metadata "$dir" 'imports = ["changed"]'
    commit_all "$dir" "contract edit"
    expect_fail "$dir" "$base" "SDK version 0.14.0 must have a higher minor"
}

patch_only_sdk_with_contract_edit_fails() {
    local dir=$1 base
    setup_release_repo "$dir"
    base=$(head_sha "$dir")
    write_wit "$dir" 0.15.0
    write_metadata "$dir" 'imports = ["changed"]'
    write_sdk_manifest "$dir" 0.14.1
    commit_all "$dir" "contract edit"
    expect_fail "$dir" "$base" "SDK version 0.14.1 must have a higher minor"
}

minor_wit_and_sdk_bumps_pass() {
    local dir=$1 base
    setup_release_repo "$dir"
    base=$(head_sha "$dir")
    write_wit "$dir" 0.15.0
    write_metadata "$dir" 'imports = ["changed"]'
    write_sdk_manifest "$dir" 0.15.0
    commit_all "$dir" "contract revision"
    expect_pass "$dir" "$base"
}

major_sdk_bump_with_contract_edit_passes() {
    local dir=$1 base
    setup_release_repo "$dir"
    base=$(head_sha "$dir")
    write_wit "$dir" 0.15.0
    write_metadata "$dir" 'imports = ["changed"]'
    write_sdk_manifest "$dir" 1.0.0
    commit_all "$dir" "contract revision"
    expect_pass "$dir" "$base"
}

missing_release_tag_fails() {
    local dir=$1 base
    init_repo "$dir"
    write_wit "$dir" 0.14.0
    write_metadata "$dir"
    write_sdk_manifest "$dir" 0.14.0
    commit_all "$dir" initial
    base=$(head_sha "$dir")
    expect_fail "$dir" "$base" "no reachable kawi-plugin-sdk-v* tag"
}

missing_baseline_file_fails() {
    local dir=$1 base
    init_repo "$dir"
    write_wit "$dir" 0.14.0
    write_sdk_manifest "$dir" 0.14.0
    commit_all "$dir" "release without metadata"
    git -C "$dir" tag "$RELEASE_TAG"
    base=$(head_sha "$dir")
    write_metadata "$dir"
    commit_all "$dir" "add metadata"
    expect_fail "$dir" "$base" "missing or unreadable file '$METADATA_PATH' at $RELEASE_TAG"
}

malformed_current_package_version_fails() {
    local dir=$1 base
    setup_release_repo "$dir"
    base=$(head_sha "$dir")
    write_wit "$dir" 0.15
    write_sdk_manifest "$dir" 0.15.0
    commit_all "$dir" "bad package version"
    expect_fail "$dir" "$base" "malformed package version '0.15'"
}

malformed_baseline_crate_version_fails() {
    local dir=$1 base
    init_repo "$dir"
    write_wit "$dir" 0.14.0
    write_metadata "$dir"
    write_sdk_manifest "$dir" 0.14
    commit_all "$dir" release
    git -C "$dir" tag "$RELEASE_TAG"
    base=$(head_sha "$dir")
    write_wit "$dir" 0.15.0
    write_metadata "$dir" 'imports = ["changed"]'
    write_sdk_manifest "$dir" 0.15.0
    commit_all "$dir" "contract revision"
    expect_fail "$dir" "$base" "malformed crate version '0.14'"
}

unversioned_edit_after_unreleased_bump_fails() {
    local dir=$1 base
    setup_release_repo "$dir"
    write_wit "$dir" 0.15.0
    write_metadata "$dir" 'imports = ["first"]'
    write_sdk_manifest "$dir" 0.15.0
    commit_all "$dir" "unreleased contract revision"
    base=$(head_sha "$dir")
    write_metadata "$dir" 'imports = ["second"]'
    commit_all "$dir" "unversioned metadata edit"
    expect_fail "$dir" "$base" "WIT package version 0.15.0 must differ from base"
}

run_test() {
    local name=$1
    local dir="$TMP_ROOT/$name"
    local status
    set +e
    ( set -e; "$name" "$dir" )
    status=$?
    set -e
    if (( status == 0 )); then
        printf 'ok %s\n' "$name"
    else
        printf 'not ok %s\n' "$name" >&2
        FAILURES=$((FAILURES + 1))
    fi
}

run_test unchanged_contract_sources_pass
run_test sdk_only_patch_passes
run_test changed_wit_with_same_version_fails
run_test metadata_edit_without_wit_bump_fails
run_test patch_only_wit_bump_fails
run_test skipped_wit_minor_bump_fails
run_test unchanged_sdk_with_contract_edit_fails
run_test patch_only_sdk_with_contract_edit_fails
run_test minor_wit_and_sdk_bumps_pass
run_test major_sdk_bump_with_contract_edit_passes
run_test missing_release_tag_fails
run_test missing_baseline_file_fails
run_test malformed_current_package_version_fails
run_test malformed_baseline_crate_version_fails
run_test unversioned_edit_after_unreleased_bump_fails

if (( FAILURES > 0 )); then
    printf '%d contract version check test(s) failed\n' "$FAILURES" >&2
    exit 1
fi
