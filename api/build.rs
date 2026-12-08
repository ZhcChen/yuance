// sqlx::migrate! 在编译期嵌入 migrations/；新增或修改迁移文件时必须触发重新编译，
// 否则增量构建（含 Docker 缓存的 target 目录）会沿用旧的迁移列表。
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
