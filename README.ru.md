<p align="center"><img src="docs/screenshots/banner.jpg" alt="Kae Mods – менеджер модов для Deadlock" width="100%"></p>

<h1 align="center">Kae Mods</h1>

<p align="center">Бесплатный менеджер модов для Deadlock с открытым кодом.<br>Ставит моды в один клик, обновляет их и помогает найти тот, что сломался после патча.</p>

<p align="center">
  <b><a href="https://kaemods.cc/ru/download/">Скачать</a></b> ·
  <a href="https://kaemods.cc/ru/">Сайт</a> ·
  <a href="https://kaemods.cc/ru/news/how-to-install-deadlock-mods/">Как установить моды</a> ·
  <a href="https://github.com/TheGudwinn/kae-mods/issues">Сообщить об ошибке</a> ·
  <a href="README.md">English</a>
</p>

| Каталог | Библиотека |
|---|---|
| ![Каталог модов](docs/screenshots/catalog.jpg) | ![Библиотека модов](docs/screenshots/library.jpg) |

| Скины героев в 3D | Сборки |
|---|---|
| ![3D-просмотр скинов](docs/screenshots/heroes.jpg) | ![Сборки модов](docs/screenshots/builds.jpg) |

## Что умеет

- Каталог GameBanana с поиском, открывается и без сети
- Установка `.zip`, `.7z`, `.rar` и `.vpk` в один клик, очередь загрузок с паузой
- Включение, отключение, порядок загрузки, отмена действия
- Обновление модов, в том числе установленных другими менеджерами
- Скины героев в 3D с анимациями способностей
- После патча: список рискованных модов, отключение одной кнопкой и поиск сломанного половинами
- Профили с кодом в одну строку и сборки игроков на [kaemods.cc](https://kaemods.cc/ru/builds/)
- Прокси HTTP, HTTPS, SOCKS5, зеркала и диагностика сети

## Установка

Нужны Windows 10 или 11 и Deadlock из Steam. Файлы лежат в [релизах](https://github.com/TheGudwinn/kae-mods/releases/latest):

- `Kae-Mods-Deadlock-…-installer.exe` – только Deadlock
- `Kae-Mods-…-installer.exe` – Deadlock и раздел Minecraft

Рядом есть portable-версии: работают без установки и сами не обновляются. Если SmartScreen предупредит, нажмите «Подробнее», затем «Выполнить в любом случае»

## Безопасность

Телеметрии нет, библиотека хранится на вашем компьютере. Из архивов модов извлекаются только файлы ресурсов, ничего не запускается. Перед изменением `gameinfo.gi` делается копия

Список серверов, к которым обращается программа, и сборка из исходников описаны в [английском README](README.md)

## Благодарности

3D-просмотр героев, чтение моделей Source 2 и пресеты производительности взяты из [Deadlock Mod Manager](https://github.com/deadlock-mod-manager/deadlock-mod-manager) – [Stormix](https://github.com/Stormix) и участники проекта (GPL-3.0). Разбор форматов Source 2 опирается на [ValveResourceFormat](https://github.com/ValveResourceFormat/ValveResourceFormat) (MIT). Подробности в [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES.md)

## Лицензия

[GPL-3.0](LICENSE). Проект сообщества, не связан с Valve
