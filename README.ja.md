[English](README.md) | [한국어](README.ko.md) | **日本語** | [简体中文](README.zh-CN.md)

# bmo-review

git チェックアウトを対象にコードレビューを行う、独自の API を持つ単一のサービスです。設定で指定したチェックアウトを
それぞれ特定のリビジョンで読み取り(ツリー、ファイル、コミットと各コミットの diff、内容検索と定義検索)、リビジョンに
対するレビューと、その行・ファイル・フォルダへのコメントを扱い、レビューからジョブサービスへ項目を登録します。
チェックアウトには何も書き込みません。コンソールの読み手には、アカウントサービスの関係チェックがそのアカウントに
許可したプロジェクトだけが見えます。ジョブサービス、アカウントサービス、レシーバーには、`docs/api.md` に挙げたとおり、先方が公開している
クライアントを通してのみアクセスします。

このサービスは独自のクライアント(`bmo_review::client`)、OpenAPI ドキュメント(`docs/openapi.json`、
`bmo-review openapi` で出力)、そしてハーネスプラグインを公開します。ハーネスプラグインは MCP サーバー
`bmo-review mcp` と、`plugin/skills/` 配下の `bmo-review` スキルから成ります。

## テスト

個人データのルール(`PERSONAL-DATA.md`)はテストベッドの `personal-data` チェックが守ります。

- `tests/` は、ルートごとに受け付ける資格情報、読み手が読める範囲、保存される記録、他サービスの呼び出しを守ります。
- `client/tests/browser/` は、画面が書きかけの文章を確認なしに破棄しないことと、一覧を読み直せることを守ります。
- `client/tests/words/` は、すべての言語パックのキーとプレースホルダーが一致することを守ります。

ブラウザテストは開発ホスト `client/dev-app/` で画面を開きます。このホストは `BMO_DEV_REVIEW_ADDRESS` と
`BMO_DEV_REVIEW_TOKEN` がないと起動しません。

## 構成

| フォルダ | 内容 |
|---|---|
| `src/` | サービス、クライアント、OpenAPI ドキュメント、MCP サーバー。一つのクレートを複数のモジュールに分けたもの |
| `migrations/` | ストア。これらの SQL 文を順に実行してテーブルを作る |
| `plugin/` | ハーネスプラグインのスキル `bmo-review` |
| `tools/` | ホスト型ツール `code-review`: マニフェスト、各エントリのスキーマ、マニュアル |
| `examples/` | ホスト型ツールのスキーマを書き出す例 `cargo run --example tool_schemas` |
| `client/` | コンソールバンドル。コードレビュー画面、英語・韓国語・日本語・簡体字中国語の独自言語パック、`bundle/` 配下のビルド、`dev-app/` 配下の開発ホスト、ブラウザテストを持つ独立したプロジェクト |
| `deploy/` | サービスのユーザーユニット |
| `docs/` | サービスの動作を定める正典ドキュメントと OpenAPI ドキュメント |
| `tests/` | サービスのテスト |

ルートには Cargo マニフェスト、`LICENSE`、`testbed.toml`、`install.toml`、`rustfmt.toml`、`CLAUDE.md`、
`PERSONAL-DATA.md`、`korean-ledger.json`、`settings.toml`、そしてデプロイ時に与えるローカル設定の例である
`settings.local.toml.example` があります。

## コンソールバンドル

`client/` は、コードレビュー画面を bmo-ui のコンソールプラグイン規約(bmo-ui `docs/console-bundles.md`)に沿った
コンソールバンドルとして収めています。bmo-chat の `shared-versions.toml` が固定する bmo-ui リリースの上に作られ、
そのファイルはリリースコマンドが書き出したまま `client/vendor/` に置かれています。`bun run bundle` は bmo-ui の
バンドルビルドでこれを `client/dist/` にビルドし、デプロイはリリースが有効になる前にそれをリリース内にビルドします。
サービスは bmo-chat の `bmo-console-face` を通してバンドルを配信し(`docs/api.md`、「The console face」)、画面の
文言は `client/i18n/` 配下の独自パックにあります。同じソースは Nuxt プロジェクトとして型チェックされ、その型は
`bun run api` で OpenAPI ドキュメントから生成します。バンドルのチェックは `client/` 内で実行する
`bun install --frozen-lockfile && bun run typecheck` です。

## ドキュメント

| ドキュメント | 内容 |
|---|---|
| `docs/code-review.md` | コードレビュー: プロジェクト、読み取るリビジョン、境界と除外、検索、レビュー、コメントと登録 |
| `docs/screen.md` | コンソール画面の形 |
| `docs/api.md` | ルートとその応答・コード、イベント、他ユニットの呼び出し、クライアント、ハーネスプラグイン、コンソールフェイスと設定 |
| `docs/openapi.json` | 同じルート、ボディ、ツールを、サービスの型から生成した OpenAPI 3.1 ドキュメント |
| `PERSONAL-DATA.md` | このリポジトリに決して置いてはならないもの(人の名前、住所、パス、デバイスやネットワークの情報、ルームのメンバーや会社の情報、実際の会話の一行)と、それを守るチェック |

## バージョン

バージョンはセットのもので、ビルド時に git タグから読み取ります。クレートのマニフェストのバージョンは動かない
プレースホルダーです。バージョンはオーナーが宣言したリリースでのみ変わります(`docs/api.md`、「Versions」)。
