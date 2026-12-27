#!/bin/sh
# 맥에서 한 번 실행한다: sh build.sh (러스트와 Xcode 명령줄 도구가 필요하다)
cd "$(dirname "$0")" || exit 1
# 연결된 Tern은 이 폴더가 바뀔 때마다 플러그인을 다시 불러온다. 빌드 중간 파일은 밖에 둔다.
export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/tern-gestures-target"
cargo build --release --locked && rm -f gesture && cp "$CARGO_TARGET_DIR/release/gesture" gesture
