[English](README.md) | [한국어](README.ko.md) | [日本語](README.ja.md) | **简体中文**

# bmo-review

基于 git 检出目录进行代码审查的单一服务，带有自己的 API。它按设置中列出的检出目录，在某个修订版本上读取每一个
(目录树、文件、提交及每个提交的 diff、内容搜索和定义搜索)；管理针对修订版本的审查，以及挂在其中行、文件和文件夹上的
评论；并能从审查向作业服务提交条目。它从不向检出目录写入任何内容。控制台的读者只能看到账户服务的
关系检查为其账户允许的项目。对作业服务、账户服务和接收器的访问只通过对方发布的客户端进行，如 `docs/api.md` 所列。

该服务发布自己的客户端(`bmo_review::client`)、OpenAPI 文档(`docs/openapi.json`，由 `bmo-review openapi`
输出)以及 harness 插件：MCP 服务器 `bmo-review mcp` 和 `plugin/skills/` 下的 `bmo-review` 技能。

## 测试

个人数据规则(`PERSONAL-DATA.md`)由测试台的 `personal-data` 检查来保证。

- `tests/` 保证每条路由接受的凭据、读者可读的范围、存储的记录以及对其他服务的调用。
- `client/tests/browser/` 保证界面不会未经询问就丢弃已写内容，并且列表可以重新读取。
- `client/tests/words/` 保证所有语言包的键和占位符一致。

浏览器测试在开发宿主 `client/dev-app/` 中打开界面，缺少 `BMO_DEV_REVIEW_ADDRESS` 和 `BMO_DEV_REVIEW_TOKEN` 时该宿主不会启动。

## 目录结构

| 文件夹 | 内容 |
|---|---|
| `src/` | 服务、客户端、OpenAPI 文档和 MCP 服务器，一个 crate 拆分为多个模块 |
| `migrations/` | 存储，按顺序执行这些语句来建表 |
| `plugin/` | harness 插件的技能 `bmo-review` |
| `tools/` | 托管工具 `code-review`：清单、各条目的 schema 与手册 |
| `examples/` | 写出托管工具 schema 的示例 `cargo run --example tool_schemas` |
| `client/` | 控制台包：代码审查界面、自带的英语、韩语、日语和简体中文语言包、`bundle/` 下的构建、`dev-app/` 下的开发宿主以及浏览器测试，是一个独立项目 |
| `deploy/` | 服务的用户单元 |
| `docs/` | 描述服务行为的规范文档，以及 OpenAPI 文档 |
| `tests/` | 服务的测试 |

根目录下有 Cargo 清单、`LICENSE`、`testbed.toml`、`install.toml`、`rustfmt.toml`、`CLAUDE.md`、
`PERSONAL-DATA.md`、`korean-ledger.json`、`settings.toml`，以及部署时提供的本地设置示例
`settings.local.toml.example`。

## 控制台包

`client/` 将代码审查界面按照 bmo-ui 的控制台插件约定(bmo-ui `docs/console-bundles.md`)做成控制台包。它基于
bmo-chat 的 `shared-versions.toml` 锁定的 bmo-ui 发行版构建，该文件按发行命令写出的原样放在 `client/vendor/` 中。
`bun run bundle` 使用 bmo-ui 的包构建将其构建到 `client/dist/`，部署会在发行版上线前将其构建进发行版。服务通过
bmo-chat 的 `bmo-console-face` 提供该包(`docs/api.md`，「The console face」)，界面文案放在 `client/i18n/` 下
自己的语言包中。同一套源码也作为 Nuxt 项目进行类型检查，其类型由 `bun run api` 从 OpenAPI 文档生成。包的检查是在
`client/` 中运行 `bun install --frozen-lockfile && bun run typecheck`。

## 文档

| 文档 | 内容 |
|---|---|
| `docs/code-review.md` | 代码审查：项目、读取的修订版本、边界与排除项、搜索、审查、评论和提交 |
| `docs/screen.md` | 控制台界面的形态 |
| `docs/api.md` | 路由及其响应和代码、事件、对其他单元的调用、客户端、harness 插件、控制台入口和设置 |
| `docs/openapi.json` | 由服务的类型生成的 OpenAPI 3.1 文档，涵盖同样的路由、请求体和工具 |
| `PERSONAL-DATA.md` | 本仓库中绝不允许出现的内容(个人的姓名、地址、路径、设备或网络信息，房间成员或公司的信息，真实对话中的任何一句)，以及保证这一点的检查 |

## 版本

版本是整个套件的版本，在构建时从 git 标签读取；crate 清单中的版本是从不变动的占位值。版本只在所有者宣布的发行时
变动(`docs/api.md`，「Versions」)。
