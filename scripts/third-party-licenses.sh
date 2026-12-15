#!/usr/bin/env bash
# =============================================================================
#  Third-party licence report for the Rust crates linked into bash-guard.
#
#  Usage:
#     scripts/third-party-licenses.sh --check  [--target <rust-target>]
#     scripts/third-party-licenses.sh --dep5   [--target <rust-target>]
#     scripts/third-party-licenses.sh --list   [--target <rust-target>]
#
#  --check  fails if a crate has no licence or a licence that is not on the
#           allow-list of GPL-3.0-compatible licences below.
#  --dep5   prints DEP-5 (debian/copyright) paragraphs for every crate that is
#           statically linked into the binary, followed by the full text of
#           every licence that is not in /usr/share/common-licenses.
#  --list   prints "name version licence" (one crate per line).
#
#  Only crates that end up INSIDE the binary are considered: normal
#  dependencies reachable from bash-guard for the given target. Build-only,
#  dev-only and proc-macro crates are excluded (they are not redistributed).
#
#  Requirements: cargo, jq.
# =============================================================================
set -euo pipefail

cd "$(dirname "$0")/.."

MODE=""
TARGET=""
while [[ $# -gt 0 ]]; do
  case $1 in
    --check|--dep5|--list) MODE=${1#--} ;;
    --target) TARGET=${2:?--target needs a value}; shift ;;
    -h|--help) sed -n '2,22p' "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done
[[ -n $MODE ]] || { echo "usage: $0 --check|--dep5|--list [--target <triple>]" >&2; exit 2; }
command -v jq >/dev/null 2>&1 || { echo "jq is required" >&2; exit 1; }

if [[ -z $TARGET ]]; then
  TARGET=$(rustc -vV | sed -n 's/^host: //p')
fi

# GPL-3.0-compatible licences accepted for statically linked code. Any crate
# whose licence expression does not allow at least one of them is rejected.
ALLOWED="MIT Apache-2.0 Apache-2.0-WITH-LLVM-exception BSL-1.0 Unlicense Zlib ISC BSD-2-Clause BSD-3-Clause 0BSD CC0-1.0 MPL-2.0 Unicode-3.0 Unicode-DFS-2016 GPL-3.0 GPL-3.0-only GPL-3.0-or-later LGPL-3.0 LGPL-3.0-only LGPL-3.0-or-later"

# "name<TAB>version<TAB>licence<TAB>authors" for every linked crate.
crates=$(cargo metadata --format-version 1 --locked --filter-platform "$TARGET" | jq -r '
  . as $m
  | ($m.packages | map({key: .id, value: .}) | from_entries) as $pkgs
  # proc-macro crates run inside the compiler: neither they nor their own
  # dependencies end up in the binary, so the walk never enters them.
  | ($m.packages | map(select(any(.targets[]; .kind | index("proc-macro"))) | .id)) as $procs
  | ($m.resolve.nodes | map({key: .id,
        value: [ .deps[] | select(any(.dep_kinds[]; .kind == null)) | .pkg
                 | select(. as $d | $procs | index([$d]) | not) ]})
     | from_entries) as $graph
  | def reach($todo; $seen):
      if ($todo | length) == 0 then $seen
      else ($todo[0]) as $h
        | if ($seen | index([$h])) then reach($todo[1:]; $seen)
          else reach($todo[1:] + ($graph[$h] // []); $seen + [$h]) end
      end;
  reach([$m.resolve.root]; [])
  | map($pkgs[.])
  | map(select(.id != $m.resolve.root))
  | sort_by(.name)
  | .[]
  | [ .name, .version, (.license // ""),
      ((.authors // []) | map(sub(" *<[^>]*>"; "")) | join(", ")) ]
  | @tsv
')

case $MODE in
  list)
    printf '%s\n' "$crates" | awk -F'\t' '{ printf "%-24s %-10s %s\n", $1, $2, $3 }'
    exit 0
    ;;
  check)
    bad=0
    while IFS=$'\t' read -r name version license _; do
      [[ -n $name ]] || continue
      if [[ -z $license ]]; then
        echo "✖ $name $version: no licence declared" >&2; bad=1; continue
      fi
      # Split the SPDX expression on OR (and the legacy "/") and accept the
      # crate if ANY alternative is fully made of allowed licences.
      expr=${license//\// OR }
      expr=${expr//(/}; expr=${expr//)/}
      expr=${expr// WITH /-WITH-}
      ok=0
      while IFS= read -r alt; do
        alt_ok=1
        for lic in ${alt// AND / }; do
          [[ " $ALLOWED " == *" $lic "* ]] || alt_ok=0
        done
        (( alt_ok )) && ok=1
      done < <(printf '%s\n' "$expr" | sed 's/ OR /\n/g')
      if (( ok )); then
        echo "✔ $name $version: $license"
      else
        echo "✖ $name $version: licence '$license' is not on the GPL-3.0-compatible allow-list" >&2
        bad=1
      fi
    done <<< "$crates"
    if (( bad )); then
      echo "Licence check FAILED: review the crates above before releasing." >&2
      exit 1
    fi
    echo "Licence check passed: every statically linked crate is GPL-3.0 compatible."
    exit 0
    ;;
esac

# ---------------------------------------------------------------------------
# --dep5
# ---------------------------------------------------------------------------

# SPDX identifier -> Debian (DEP-5) short name.
to_dep5() {
  local s=$1
  s=${s//\// OR }
  s=${s// OR / or }
  s=${s// AND / and }
  s=$(printf '%s' "$s" | sed -E 's/\bMIT\b/Expat/g; s/Apache-2\.0 WITH LLVM-exception/Apache-2.0-with-LLVM-exception/g')
  printf '%s' "$s"
}

declare -A used=()
while IFS=$'\t' read -r name version license authors; do
  [[ -n $name ]] || continue
  dep5=$(to_dep5 "$license")
  [[ -n $authors ]] || authors="The $name developers"
  echo "Files: vendor/$name-$version/*"
  echo "Copyright: $authors"
  echo "License: $dep5"
  echo "Comment: Rust crate $name $version, statically linked into /usr/bin/bash-guard."
  echo ""
  for l in $(printf '%s' "$dep5" | sed 's/[()]//g; s/ or / /g; s/ and / /g'); do
    used[$l]=1
  done
done <<< "$crates"

licence_text() {
  case $1 in
    Apache-2.0)
      cat <<'EOF'
License: Apache-2.0
 Licensed under the Apache License, Version 2.0 (the "License"); you may not
 use this file except in compliance with the License.
 .
 On Debian systems, the complete text of the Apache License, Version 2.0 can
 be found in "/usr/share/common-licenses/Apache-2.0".
EOF
      ;;
    Expat)
      cat <<'EOF'
License: Expat
 Permission is hereby granted, free of charge, to any person obtaining a copy
 of this software and associated documentation files (the "Software"), to deal
 in the Software without restriction, including without limitation the rights
 to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 copies of the Software, and to permit persons to whom the Software is
 furnished to do so, subject to the following conditions:
 .
 The above copyright notice and this permission notice shall be included in
 all copies or substantial portions of the Software.
 .
 THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
 SOFTWARE.
EOF
      ;;
    BSL-1.0)
      cat <<'EOF'
License: BSL-1.0
 Boost Software License - Version 1.0 - August 17th, 2003
 .
 Permission is hereby granted, free of charge, to any person or organization
 obtaining a copy of the software and accompanying documentation covered by
 this license (the "Software") to use, reproduce, display, distribute,
 execute, and transmit the Software, and to prepare derivative works of the
 Software, and to permit third-parties to whom the Software is furnished to
 do so, all subject to the following:
 .
 The copyright notices in the Software and this entire statement, including
 the above license grant, this restriction and the following disclaimer,
 must be included in all copies of the Software, in whole or in part, and
 all derivative works of the Software, unless such copies or derivative
 works are solely in the form of machine-executable object code generated by
 a source language processor.
 .
 THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 FITNESS FOR A PARTICULAR PURPOSE, TITLE AND NON-INFRINGEMENT. IN NO EVENT
 SHALL THE COPYRIGHT HOLDERS OR ANYONE DISTRIBUTING THE SOFTWARE BE LIABLE
 FOR ANY DAMAGES OR OTHER LIABILITY, WHETHER IN CONTRACT, TORT OR OTHERWISE,
 ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
 DEALINGS IN THE SOFTWARE.
EOF
      ;;
    Unlicense)
      cat <<'EOF'
License: Unlicense
 This is free and unencumbered software released into the public domain.
 .
 Anyone is free to copy, modify, publish, use, compile, sell, or distribute
 this software, either in source code form or as a compiled binary, for any
 purpose, commercial or non-commercial, and by any means.
 .
 In jurisdictions that recognize copyright laws, the author or authors of
 this software dedicate any and all copyright interest in the software to the
 public domain. We make this dedication for the benefit of the public at
 large and to the detriment of our heirs and successors. We intend this
 dedication to be an overt act of relinquishment in perpetuity of all present
 and future rights to this software under copyright law.
 .
 THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 AUTHORS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN
 ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION
 WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
 .
 For more information, please refer to <https://unlicense.org/>
EOF
      ;;
    Zlib)
      cat <<'EOF'
License: Zlib
 This software is provided 'as-is', without any express or implied warranty.
 In no event will the authors be held liable for any damages arising from the
 use of this software.
 .
 Permission is granted to anyone to use this software for any purpose,
 including commercial applications, and to alter it and redistribute it
 freely, subject to the following restrictions:
 .
 1. The origin of this software must not be misrepresented; you must not
    claim that you wrote the original software. If you use this software in a
    product, an acknowledgment in the product documentation would be
    appreciated but is not required.
 2. Altered source versions must be plainly marked as such, and must not be
    misrepresented as being the original software.
 3. This notice may not be removed or altered from any source distribution.
EOF
      ;;
    ISC|0BSD)
      cat <<EOF
License: $1
 Permission to use, copy, modify, and/or distribute this software for any
 purpose with or without fee is hereby granted$([[ $1 == ISC ]] && printf ', provided that the above\n copyright notice and this permission notice appear in all copies').
 .
 THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
 WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
 MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY
 SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
 WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION
 OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN
 CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
EOF
      ;;
    BSD-2-Clause|BSD-3-Clause)
      echo "License: $1"
      cat <<'EOF'
 Redistribution and use in source and binary forms, with or without
 modification, are permitted provided that the following conditions are met:
 .
 1. Redistributions of source code must retain the above copyright notice,
    this list of conditions and the following disclaimer.
 2. Redistributions in binary form must reproduce the above copyright notice,
    this list of conditions and the following disclaimer in the documentation
    and/or other materials provided with the distribution.
EOF
      if [[ $1 == BSD-3-Clause ]]; then
        cat <<'EOF'
 3. Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived from this
    software without specific prior written permission.
EOF
      fi
      cat <<'EOF'
 .
 THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
 AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
 IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
 ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE
 LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
 CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
 SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
 INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
 CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
 ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
 POSSIBILITY OF SUCH DAMAGE.
EOF
      ;;
    MPL-2.0|CC0-1.0|LGPL-3.0*|GPL-3.0*)
      local base=${1%%-only}; base=${base%%-or-later}
      cat <<EOF
License: $1
 On Debian systems, the complete text of this licence can be found in
 "/usr/share/common-licenses/$base".
EOF
      ;;
    *)
      cat <<EOF
License: $1
 The full text of this licence is available at
 https://spdx.org/licenses/$1.html
EOF
      ;;
  esac
  echo ""
}

for l in $(printf '%s\n' "${!used[@]}" | LC_ALL=C sort); do
  [[ $l == GPL-3 ]] && continue   # emitted by build-deb.sh
  licence_text "$l"
done
