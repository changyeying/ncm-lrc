# ncm-lrc

网易云音乐专辑歌词自动获取与双语合并 CLI 工具（Rust 单文件零依赖）。

## 功能特性

- **多层级启动识别**：支持在音乐库根目录、专辑目录、分碟子目录（如 `辿 (CD1)`）任意层级运行。
- **分碟与资料过滤**：自动识别 `CD1`/`Disc`/`分盘` 子目录并按分碟对齐，跳过 `Scans`、`Booklet`、`特典` 等非音频目录。
- **双语时间轴合并**：将原歌词（`lrc`）与翻译歌词（`tlyric`）按时间戳双行并列合并，UTF-8 编码输出。
- **命名模板与补位**：默认 `03. 歌名.lrc`，支持 `${id}`、`${index}`、`${name}`、`${singer}`、`${album}` 及 `$fillLength(内容,填充符,长度)`。
- **容错与登录态**：支持 Cookie 注入、纯音乐/无歌词跳过、已有 `.lrc` 策略（`skip`/`overwrite`）、`--dry-run` 预览与失败汇总。

## 安装与构建

```bash
cargo build --release
# 产物位于 target/release/ncm-lrc
```

## 使用示例

```bash
# 在当前专辑或分碟目录内直接运行
ncm-lrc

# 指定音乐库根目录并先预览
ncm-lrc ~/Music/Catch --dry-run

# 传入 Cookie 并覆盖已有歌词
ncm-lrc --cookie "MUSIC_U=..." --on-existing overwrite
```
