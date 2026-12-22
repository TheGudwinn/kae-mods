# Безопасность модпаков
Этап: сделано в fix/install-reliability (2026-12-22), тесты прошли.
Контекст: запись overrides/C:/… или overrides/../ в паке писала файл вне сборки.
Решение: любой путь из пака идёт через safe_rel, версии через safe_version; файл до 1 ГБ, распаковка до 4 ГБ, счёт по факту, а не по заголовку.
Связи: src-tauri/src/minecraft/mod.rs, modpack.rs, share.rs
