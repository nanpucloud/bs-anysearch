#!/usr/bin/env bash
# 发布 bs-anysearch 插件归档：版本预检 → 测试 → release 构建 → 打包 → 校验和 → annotated tag。
# 签名必须离线人工完成；本脚本不接触私钥。
set -euo pipefail

cd "$(dirname "$0")/.."

VERSION=$(awk -F'"' '/^version = /{print $2; exit}' Cargo.toml)
TAG="v${VERSION}"
NAME="bs-anysearch-source-${VERSION}"
STAGE="dist/${NAME}"
NO_TAG=0
ALLOW_DIRTY=0

for arg in "$@"; do
  case "$arg" in
    --no-tag) NO_TAG=1 ;;
    --allow-dirty) ALLOW_DIRTY=1 ;;
    *)
      echo "未知参数：$arg" >&2
      exit 2
      ;;
  esac
done

if [ -z "$VERSION" ]; then
  echo "无法从 Cargo.toml 读取版本" >&2
  exit 1
fi
if [ "$ALLOW_DIRTY" -eq 0 ] && [ -n "$(git status --porcelain)" ]; then
  echo "工作区不干净：先提交，或加 --allow-dirty 仅打包" >&2
  exit 1
fi
if [ "$NO_TAG" -eq 0 ] && git rev-parse -q --verify "refs/tags/${TAG}" >/dev/null; then
  echo "tag ${TAG} 已存在" >&2
  exit 1
fi

cargo fmt --all --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --locked --offline
cargo build --release --locked --offline

rm -rf "$STAGE" "dist/${NAME}.zip"
mkdir -p "${STAGE}/bin"
cp manifest.proposed.json "${STAGE}/manifest.json"
cp config.schema.json "${STAGE}/config.schema.json"
cp target/release/bs-anysearch-engine "${STAGE}/bin/bs-anysearch-engine"
(cd "$STAGE" && zip -qr "../${NAME}.zip" .)

if [ -f dist/SHA256SUMS ]; then
  grep -v "  ${NAME}.zip$" dist/SHA256SUMS > dist/SHA256SUMS.tmp || true
else
  : > dist/SHA256SUMS.tmp
fi
(cd dist && sha256sum "${NAME}.zip" >> SHA256SUMS.tmp && mv SHA256SUMS.tmp SHA256SUMS)
python3 scripts/check_release.py

if [ "$NO_TAG" -eq 0 ]; then
  git tag -a "$TAG" -m "bs-anysearch ${VERSION}"
fi

cat <<EOF
已生成：
  dist/${NAME}.zip
  dist/SHA256SUMS

提醒：
  1. zip 内 manifest.json 的 public_key/signature 仍是占位符，必须离线签名后替换。
  2. 签名前该 zip 不可安装；签名后按铂书 process 泳道安装。
  3. 发布：git push origin ${TAG}
EOF
