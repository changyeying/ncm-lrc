# ncm-lrc

[![CI](https://github.com/changyeying/ncm-lrc/actions/workflows/ci.yml/badge.svg)](https://github.com/changyeying/ncm-lrc/actions/workflows/ci.yml)
[![Release](https://github.com/changyeying/ncm-lrc/actions/workflows/release.yml/badge.svg)](https://github.com/changyeying/ncm-lrc/actions/workflows/release.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

网易云音乐专辑歌词自动获取与双语合并 CLI 工具（Rust 单文件零依赖）。

## 功能特性

- **多层级启动识别**：支持在音乐库根目录、专辑目录、分碟子目录任意层级运行。
- **分碟与资料过滤**：自动识别 `CD1`/`Disc`/`分盘` 子目录并按分碟对齐，跳过 `Scans`、`Booklet`、`特典` 等非音频目录。
- **双语时间轴合并**：将原歌词（`lrc`）与翻译歌词（`tlyric`）按时间戳双行并列合并，UTF-8 编码输出。
- **命名模板与补位**：默认 `03. 歌名.lrc`，支持 `${id}`、`${index}`、`${name}`、`${singer}`、`${album}` 及 `$fillLength(内容,填充符,长度)`。
- **链接直连模式**：直接把网易云单曲 / 专辑链接（`music.163.com/song?id=`、`/album?id=`、`y.music.163.com/m/...`）作为参数传入，即可跳过本地检索直接下载歌词。
- **容错与登录态**：支持 Cookie 注入、纯音乐/无歌词跳过、已有 `.lrc` 策略（`skip`/`overwrite`）、`--dry-run` 预览与失败汇总。

## 安装

### 方式一：下载预编译二进制（推荐）

前往 [GitHub Releases](https://github.com/changyeying/ncm-lrc/releases) 下载对应平台的压缩包（支持 Linux x86_64/ARM64、Windows x86_64、macOS Intel/Apple Silicon），解压后将 `ncm-lrc`（Windows 为 `ncm-lrc.exe`）放到 `PATH` 目录即可使用。

### 方式二：从源码构建

```bash
git clone https://github.com/changyeying/ncm-lrc.git
cd ncm-lrc
cargo build --release
# 产物位于 target/release/ncm-lrc
```

## 使用示例

```bash
# 在当前专辑或分碟目录内直接运行
ncm-lrc

# 指定音乐库根目录并先预览匹配结果
ncm-lrc ~/Music/Catch --dry-run

# 直接下载单曲歌词（默认输出「歌名.lrc」到当前目录）
ncm-lrc 'https://music.163.com/#/song?id=186016'

# 直接下载整张专辑歌词到指定目录（多碟专辑自动加「碟号-」前缀）
ncm-lrc 'https://music.163.com/#/album?id=78399571' --out ./lyrics

# 通过环境变量或文件传入 Cookie，并覆盖已有歌词
export NETEASE_COOKIE="MUSIC_U=..."
ncm-lrc --on-existing overwrite

# 或从文件读取 Cookie
ncm-lrc --cookie-file ~/.config/ncm_cookie.txt
```

### 链接模式说明

| 输入 | 行为 |
| --- | --- |
| `.../song?id=<id>`、`.../song/<id>` | 读取该单曲的曲名/歌手/专辑信息，输出 `<歌名>.lrc`（可用 `--template` 改回 `${index}. ${name}` 等） |
| `.../album?id=<id>`、`.../album/<id>` | 读取整张专辑曲目表，逐曲下载并按 `03. 歌名.lrc` 命名；多碟专辑自动加 `碟号-` 前缀（如 `2-03. 歌名.lrc`） |

链接模式不需要本地音频文件即可使用，默认输出到当前目录，可用 `--out <DIR>` 指定。

## 参数说明

| 参数 | 说明 | 默认值 |
| --- | --- | --- |
| `[TARGET]` | 目标路径（音乐库根目录、专辑目录或分碟目录），或网易云单曲/专辑链接 | `.` |
| `--out <DIR>` | 链接模式下的输出目录 | 当前目录 |
| `--cookie <COOKIE>` | 网易云 Cookie 字符串（也可通过 `NETEASE_COOKIE` 环境变量传入） | 无 |
| `--cookie-file <PATH>` | 从指定文件读取 Cookie 字符串 | 无 |
| `--on-existing <STRATEGY>` | 目标 `.lrc` 已存在时的处理策略：`skip` / `overwrite` | `skip` |
| `--template <TEMPLATE>` | 文件名模板，支持 `${id}`、`${index}`、`${name}`、`${singer}`、`${album}`、`$fillLength(x,pad,len)` | 目录模式 `$fillLength(${index},0,2). ${name}`；单曲链接模式 `${name}` |
| `--dry-run` | 仅预览匹配结果与输出路径，不实际写入文件 | `false` |
| `--write-instrumental` | 为纯音乐或无歌词曲目生成占位 `.lrc` 文件 | `false` |
| `--delay-ms <MS>` | 请求间隔延迟（毫秒），降低风控拦截概率 | `350` |

## Cookie 获取

- 在浏览器登录网易云音乐网页版后，打开开发者工具（F12）→ Network / Application → 复制请求头中的 `Cookie`（或核心字段 `MUSIC_U=...`）。

## 开源协议

本项目基于 [MIT License](LICENSE) 开源。
