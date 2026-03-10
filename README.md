# kagari

GitHub PR/コミットの CI 状態を監視し、GitHub Actions の失敗が確定したら `rerun-failed-jobs` を自動実行する CLI ツールです。

## インストール

```bash
cargo install --path .
```

## 使い方

```bash
GITHUB_TOKEN=<token> kagari watch-pr [owner/repo] <pr_number>
GITHUB_TOKEN=<token> kagari watch-sha [owner/repo] <sha>
```

オプション:

```bash
--max-reruns-per-check <N>  # default: 2
--max-total-reruns <N>      # default: 3
--poll <seconds>            # default: 30
--dry-run
--config <path>             # default: ./.kagari.toml
```

`owner/repo` は省略可能です。省略時は `./.kagari.toml` の `github.repository` を参照します。

```toml
[github]
repository = "octocat/Hello-World"

[watch]
max_reruns_per_check = 2
max_total_reruns = 3
poll = "30s"
dry_run = false
```

## GitHub Token

`GITHUB_TOKEN` には、対象リポジトリの Actions / Checks を読み取りでき、Actions rerun を実行できる権限が必要です。`watch-pr` / `watch-sha` は GitHub check-runs を真実として扱います。

## 現在のスコープ

- GitHub Actions の `rerun-failed-jobs` のみ対応
- CircleCI の自動 rerun には未対応
- required checks の絞り込みは行わず、GitHub 上の check-runs 全体を監視

## 注意事項

- flaky 判定は行いません。指定した rerun 上限に達すると `GIVE UP` で停止します。
- `--dry-run` では rerun API を叩かず、予定される rerun だけを表示します。
