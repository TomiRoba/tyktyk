# TykTyk 👆

**Рука на палке вместо курсора. Тыкает при каждом клике.** Бесплатно, с открытым кодом, для Windows 10 и 11.

[**Скачать установщик**](https://github.com/TomiRoba/tyktyk/releases/latest/download/TykTyk-Setup.exe) · [Версия без установки](https://github.com/TomiRoba/tyktyk/releases/latest/download/tyktyk.exe) · [English](#english)

Установщик спросит папку, ярлыки и запуск вместе с Windows. Права администратора не нужны. Удаляется через «Параметры» → «Приложения».

![Настройки](assets/settings.png)

## Что умеет

- **Тапает вместе с вами.** Чем чаще кликаете, тем сильнее замах и ярче вспышка. Клики при этом работают как обычно.
- **Пять указателей:** рука, лапа, средний палец, стрелка, звезда. Любой цвет, пять размеров.
- **Настроение** от «Нежно» до «Безудержно».
- **Звук:** стук, шлепок, чпок, писк или ваш файл. Есть громкость и отключение.
- **Рисование на экране.** Пока рука включена, зажмите правую кнопку и нажмите левую. Левая рисует, правая (или Esc) выходит. Цвет меняется в настройках. Ещё этот режим есть в меню значка в трее.
- **Режим презентации** (`Ctrl+Alt+T`): клики только тапают и не доходят до программ. Клавиатура работает.
- **Живёт в трее.** Левый клик по значку включает и выключает руку, правый открывает меню. То же делает `Ctrl+Alt+P`.
- **Несколько мониторов** с разным масштабом.
- **Обновляется сам** через GitHub Releases. Это можно отключить.

![Рисование](assets/draw.png)

## Нагрузка

Один файл меньше мегабайта, без Electron и браузера внутри. Кадры рисуются, только пока рука движется. Когда рука выключена, её поток, окна и перехват мыши не существуют.

## Полезно знать

- Показывая экран в Zoom, Meet или OBS, выбирайте **весь экран**, а не одно окно.
- Файл не подписан платным сертификатом, поэтому SmartScreen может предупредить при первом запуске: «Подробнее» → «Выполнить в любом случае».
- Над меню «Пуск» и окнами, запущенными от администратора, возвращается обычный курсор: Windows не даёт рисовать поверх них.

## Сборка

```
cargo build --release
```

Чтобы выпустить обновление: поднимите `version` в `Cargo.toml` и отправьте тег `v<версия>`. Остальное сделает GitHub Actions.

---

## English

**A hand on a stick instead of your cursor. It taps on every click.** Free and open source, for Windows 10 and 11.

[**Download the installer**](https://github.com/TomiRoba/tyktyk/releases/latest/download/TykTyk-Setup.exe) · [Portable exe](https://github.com/TomiRoba/tyktyk/releases/latest/download/tyktyk.exe)

- Faster clicking means bigger swings and louder comic bursts; clicks still work as usual.
- Five pointers, any colour, five sizes, a mood slider, built-in sounds or your own file.
- **Draw on screen:** with the hand on, hold the right button and press the left one. Left draws, right (or Esc) exits.
- **Presentation mode** (`Ctrl+Alt+T`): clicks only tap and never reach your apps.
- Lives in the tray, toggles with `Ctrl+Alt+P`, updates itself from GitHub Releases.
- Share your **entire screen**, not a single window, so others can see it.

The interface follows the Windows display language (English or Russian).

## Credits

The idea of a tapping hand pointer was inspired by [Pokey](https://pokeyapp.com/) for macOS. TykTyk is an independent project, not affiliated with it; all code, drawings and sounds here are original.

[MIT](LICENSE)
