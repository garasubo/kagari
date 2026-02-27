# kagari

GitHub PR/コミットのCI状態を監視し、失敗したジョブを自動で rerun する CLI ツール。

## インストール

```bash
cargo install --path .
```

## 使い方

```bash
# PRのCI状態を表示
GITHUB_TOKEN=<token> kagari watch-pr [owner/repo] <pr_number>

# SHAのCI状態を表示
GITHUB_TOKEN=<token> kagari watch-sha [owner/repo] <sha>

# 例
GITHUB_TOKEN=ghp_xxx kagari watch-pr octocat/Hello-World 42
```

`owner/repo` は省略可能です。省略時は `./.kagari.toml` の `github.repository` を参照します。

```toml
[github]
repository = "octocat/Hello-World"
```

## 必要な GitHub トークン

**GitHub Checks API (`/check-runs`) は fine-grained PAT からはアクセスできません。**
現時点では GitHub App のみが対応しており、fine-grained PAT には Checks 権限が存在しません。
([GitHub Community Discussion #129512](https://github.com/orgs/community/discussions/129512))

そのため、**classic PAT** を使用してください。

### classic PAT の作成手順

1. GitHub → Settings → Developer settings → Personal access tokens → **Tokens (classic)**
2. **Generate new token (classic)** をクリック
3. `repo` スコープにチェックを入れる（Checks API へのアクセスが含まれる）
4. 生成されたトークンを `GITHUB_TOKEN` 環境変数に設定する

```bash
export GITHUB_TOKEN=ghp_xxxxxxxxxxxx
```

## 注意事項

- CircleCI の自動 rerun 機能と併用しないことを推奨（二重 rerun になる）
- このツールは flaky 判定を行わない。回数制限で安全に停止する
