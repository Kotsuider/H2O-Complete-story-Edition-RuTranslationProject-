# Проект перевода H2O after and another Complete story Edition на русский язык

## Общие сведения

По умолчанию используется перевод с японского в большей половине. В настройках доступен и старый перевод с английского по [англофикатору Studio Frisay](https://nreus.github.io/H2OPatch/). Оба варианта работают на японском и английском изданиях Complete story Edition.

## Переперепереперевод, вычитка вычитки и редактура 

![Карта сценариев](Map/scenarios.svg)
Карта на 27.12.2026.\
Я абсолютно недоволен качеством перевода с английского с его артефактами и разорванными строками.  
Состояние отражено на карте. Интегрировано в патч. 
Добавил склейки и переходы на новый экран при переполнении. Склейку и именные суффиксы можно отключить в через `ПроверкаОбновленийПеревода.exe`. Резервная копия настроек находится в TrnTools/config.schema-0.*.bak.\
Видимо этот перевод со мной уже на всю жизнь.

## Статус

**Progress:**
`[▩▩▩▩▩▩▩▩▩▩▩▩▩▩▩▩▩▩▩▢] 95%`

- [x] Полный перевод
- [x] Перевод графики
- [x] Редактура
- [x] Перевод видео
- [ ] вычитка (30%)


## Установка
1. Скачайте
2. Распакуйте архив в папку, установите шрифт
3. Профит!

При установке на оригинальную японскую версию понадобится эмулятор локали.

## Редактирование патча
### Текст
См. [инструкцию по сборке пакета для установки из архивов игры](For_xlsx/h2o_rebuilder/README.md). Далее описана отдельная ручная сборка для редакторов.

Для распаковки используем [GARbro](https://github.com/morkt/GARbro/releases/tag/v1.5.44) и распаковываем все файлы из data01xxx допустим в папку H2o_ORIG.
Получаем папку со скриптами. 

Запускаем `For_xlsx\build_patch.bat`. По умолчанию он читает Markdown-таблицы из `For_xlsx/h2o_full_ruf`. Для сборки из XLSX передайте путь к книге первым аргументом, например `For_xlsx\build_patch.bat For_xlsx\h2o_full_ruf.xlsx` из корня проекта.

В Markdown приоритет текста — `TLE`, `Edit`, `TLC`, `TL`, затем оригинал. Сборщик сверяет оригинальные имена и реплики с `h2o_der` перед записью сценариев. Сохраняйте широкие пробелы `U+3000` и обозначайте обычные пробелы по краям ячейки как `&#32;`.

Границы экранов задаются в [For_xlsx/page_breaks.txt](For_xlsx/page_breaks.txt). Запись `hamaji09:0110` открывает новый экран перед репликой с этим ID. `build_patch.bat` вставляет команду очистки перед именем и голосом этой реплики.

Склейки задаются в [For_xlsx/scr.txt](For_xlsx/scr.txt). Например, `StartAS3:0439-0441` объединяет три исходные реплики в одну. Комментарий после `#` содержит номер карточки OpenBGI. Формулировки берутся из таблиц перевода.

Склейки и переходы на новый экран включены по умолчанию. Передайте `--no-scr`, чтобы отключить склейки, и `--no-page-breaks`, чтобы отключить дополнительные переходы. Флаги можно передавать вместе. Оба конфига используют исходные ID реплик. Если переход стоит внутри склейки, сборка выдаёт ошибку с её диапазоном.

Копируем файлы из `h2o_OUT` в `patch` и готово!


# Licenses, Credits & Disclaimers

## Copyright & License Notice

This repository contains both original software developed by the repository author and modified/rewritten tools based on third-party open-source code.

### Original Tools & Translation Files
Copyright (c) 2026 Kotsuider
* Distributed under the terms of the [MIT License](LICENSE).
* Applies to original utility scripts, custom translation tools, and modified Russian text assets.

### Rewritten BGI/Ethornell Engine Tools
Copyright (c) 2026 Kotsuider
Copyright (c) arcusmaximus (https://github.com/arcusmaximus)
* Distributed under the terms of the [MIT License](LICENSE).
* Core asset-handling and parsing logic is based on VNTranslationTools by @arcusmaximus.

### Portable Video Decoding (LAV Filters)
* The `lav/` directory redistributes unmodified 32-bit binary builds of **[LAV Filters](https://github.com/Nevcairiel/LAVFilters)** (v0.83) by Hendrik Leppkes (Nevcairiel), loaded dynamically at runtime via `bgi_lav_hook.dll` for portable DirectShow H.264/AAC video playback without system-wide codec installation.
* LAV Filters is licensed under the **GNU General Public License v2.0** — see [lav/COPYING](lav/COPYING). Full source code is available at https://github.com/Nevcairiel/LAVFilters.

---

## Credits & Acknowledgments

* **Original Tooling:** Custom scripts and utilities designed to manage the translation workflow were written entirely from scratch by Kotsuider.
* **BGI Engine Tooling:** Tools for parsing, text extraction, and injection compatible with the BGI/Ethornell engine were rewritten into Python by the author of this repository. The logic is deeply based on the **[VNTranslationTools](https://github.com/arcusmaximus/VNTranslationTools)** project by **[@arcusmaximus](https://github.com/arcusmaximus)**. Special thanks to @arcusmaximus for their invaluable research.
* **Script Injection Framework:** Dynamic code injection and script loading into the game process utilize the **[UniversalInjectorFramework (UIF)](https://github.com/AtomCrafty/UniversalInjectorFramework)** developed by **[@AtomCrafty](https://github.com/AtomCrafty)**. Special thanks to the author for making this project public and providing invaluable research for the visual novel modding community.
* **Portable Video Playback:** In-game H.264/AAC movie playback uses **[LAV Filters](https://github.com/Nevcairiel/LAVFilters)** (GPLv2) loaded portably via `bgi_lav_hook.dll`.

---

## Game Copyright & Non-Commercial Disclaimer

* **Original Game Assets:** All rights to the visual novel, graphics, characters, music, original text, and the **H2O √ after and another Complete story Edition** trademark belong solely to **Makura** (c) 2009. 
* **Fan Project Nature:** This repository contains a non-commercial, non-profit fan-made text modification (patch). It is distributed for free solely for educational, archival, and entertainment purposes. 
* **Requirements:** These translation files cannot be used as a standalone product and strictly require the user to already own a legitimate, legally purchased copy of the original game from the copyright holder. This repository does not host original game executables or full copyrighted media assets.

