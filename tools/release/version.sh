#!/usr/bin/env bash
# Select a version for the release workflow.
#
#   tools/release/version.sh [--repo DIR] [VERSION]   prints the version of the next release
#   tools/release/version.sh --self-test              checks the rule on throw-away repositories
#
# Tags are plain `x.y.z` (no `v`; each part a decimal number without a leading zero). The rule:
#   * VERSION given (the workflow's input `version`): it must be `x.y.z`, at least 0.0.1, and its tag must not exist
#     yet; it is the version;
#   * no VERSION (or an empty one): the highest existing `x.y.z` tag (numeric order) with its patch number + 1;
#   * no VERSION and no `x.y.z` tag at all: 0.0.1.
# Tags of another form are ignored. The tags are those of the repository DIR (default: the current directory); the
# caller fetches them first (the workflow's checkout fetches every tag). Exit status 1 with a message on stderr when
# VERSION is refused.
set -euo pipefail

die() { echo "version.sh: $*" >&2; exit 1; }

# is_version V: V is x.y.z with three decimal numbers without leading zeros (each below 2^31).
is_version() {
    [[ "$1" =~ ^(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$ ]]
}

# resolve DIR VERSION
resolve() {
    local dir="$1" want="$2" tags highest
    tags="$(git -C "$dir" tag --list)" || die "$dir is not a git repository"
    if [[ -n "$want" ]]; then
        is_version "$want" || die "'$want' is not a release version x.y.z (plain numbers, no 'v', no leading zeros)"
        [[ "$want" != 0.0.0 ]] || die "the first release version is 0.0.1, not 0.0.0"
        if grep -qxF -- "$want" <<<"$tags"; then
            die "tag $want exists already"
        fi
        echo "$want"
        return
    fi
    highest="$(grep -E '^(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$' <<<"$tags" \
        | sort -t. -k1,1n -k2,2n -k3,3n | tail -n 1 || true)"
    if [[ -z "$highest" ]]; then
        echo 0.0.1
        return
    fi
    local major minor patch
    IFS=. read -r major minor patch <<<"$highest"
    echo "$major.$minor.$((patch + 1))"
}

self_test() {
    local tmp fails=0 n=0
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' RETURN
    repo() { # repo NAME TAG...: a repository with one commit and the given tags
        local d="$tmp/$1"; shift
        git init -q "$d"
        git -C "$d" -c user.name=t -c user.email=t@t commit -q --allow-empty -m init
        local t; for t in "$@"; do git -C "$d" tag "$t"; done
    }
    expect() { # expect NAME VERSION WANT: resolve gives WANT ("FAIL" = refused)
        local got; n=$((n + 1))
        got="$(resolve "$tmp/$1" "$2" 2>/dev/null)" || got=FAIL
        if [[ "$got" == "$3" ]]; then
            echo "  ok   tags of $1, input '${2}' -> $got"
        else
            echo "  FAIL tags of $1, input '${2}' -> $got, expected $3"; fails=$((fails + 1))
        fi
    }
    repo none
    repo one 0.0.1
    repo two 0.0.9 0.1.3
    repo mixed v9.9.9 release-1 0.2.10 0.2.9 1.0 01.0.0 0.10.0
    repo big 0.0.9 0.0.10 0.0.2
    expect none "" 0.0.1
    expect one "" 0.0.2
    expect two "" 0.1.4
    expect mixed "" 0.10.1
    expect big "" 0.0.11
    expect none 1.1.1 1.1.1
    expect two 1.1.1 1.1.1
    expect two 0.1.3 FAIL
    expect one 0.0.1 FAIL
    expect none 0.0.0 FAIL
    expect none v1.0.0 FAIL
    expect none 1.0 FAIL
    expect none 1.0.0.0 FAIL
    expect none 01.0.0 FAIL
    expect none "1.0.0 " FAIL
    expect none 1.0.x FAIL
    expect none "-1.0.0" FAIL
    if [[ $fails == 0 ]]; then
        echo "version.sh self-test: $n cases passed"
    else
        echo "version.sh self-test: $fails of $n cases FAILED"
        return 1
    fi
}

dir=.
want=""
case "${1:-}" in
    --self-test) self_test; exit ;;
    -h|--help) sed -n '2,/^set -euo/p' "${BASH_SOURCE[0]}" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
esac
while [[ $# -gt 0 ]]; do
    case "$1" in
        --repo) dir="$2"; shift 2 ;;
        *) [[ -z "$want" ]] || die "one version at most"; want="$1"; [[ -n "$want" ]] || want=""; shift ;;
    esac
done
resolve "$dir" "$want"
