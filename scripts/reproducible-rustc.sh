#!/usr/bin/env bash
set -euo pipefail

rustc=$1
shift
metadata=${KAWI_FIXED_CRATE_METADATA:?}

args=()
while (($#)); do
    case "$1" in
        -C)
            if [[ ${2-} == metadata=* ]]; then
                shift 2
                continue
            fi
            ;;
        -Cmetadata=*)
            shift
            continue
            ;;
    esac
    args+=("$1")
    shift
done

exec "$rustc" "${args[@]}" -C "metadata=$metadata"
