# Android-клиент

Клиент для Android — тот же код, что и на десктопе (`crates/client`, egui), упакованный в APK крейтом
`crates/android` (NativeActivity, `android_main`). Протокол и сервер общие: телефон играет с
Linux/Windows/macOS-клиентами на одном сервере.

Требования: Android 7.0 (API 24) и новее, процессор arm64 (обычные телефоны) или x86_64 (эмуляторы).

## Установка

1. Скачайте `PocketChess-android.apk` со страницы Releases.
2. Откройте файл на телефоне и разрешите установку из этого источника (браузера/файлового менеджера).
3. При первом запуске укажите имя и адрес сервера (например `chess.example.com`), как на десктопе.
   Чтобы играть тем же профилем, что на компьютере: «У меня есть ключ профиля» и вставьте ключ из
   «Настройки → Показать ключ профиля» (кнопка-буфер в поле вставляет текст из буфера обмена).

## Чем отличается от десктопа

- Окно всегда во весь экран, интерфейс учитывает статус-бар, панель навигации, вырез камеры и
  экранную клавиатуру. Портрет: доска сверху, под ней ходы и кнопки; альбомная ориентация — как
  полный режим с боковым меню.
- Нет режимов окна, «поверх всех окон», трея, горячих клавиш, звуков и системных уведомлений
  (о ходе соперника телефон не сообщает, пока приложение закрыто — см. ROADMAP).
- Стрелки и отметки: кнопка-карандаш под доской переключает касания на рисование (касание клетки —
  отметка, проведение пальцем — стрелка). Премувы делаются как обычные ходы во время хода
  соперника; касание пустой клетки отменяет их.
- PGN/FEN копируются в буфер обмена (сохранения файла в «Загрузки» нет).
- В текстовых полях есть кнопка «Вставить»: в egui нет системного меню вставки по долгому нажатию.
  Вставленное целиком приглашение («…Код: XXXX-XXXX») превращается в код.
- Сертификаты HTTPS проверяются по встроенному набору корневых сертификатов (webpki-roots).

## Сборка

Нужны Android SDK (platform 34, build-tools 34), NDK r27, JDK 17 и cargo-apk:

```sh
rustup target add aarch64-linux-android x86_64-linux-android
cargo install cargo-apk --version 0.10.0 --locked
export ANDROID_HOME=~/Android/Sdk ANDROID_NDK_ROOT=~/Android/Sdk/ndk/27.2.12479018 JAVA_HOME=~/Android/jdk

# отладочная сборка под эмулятор (подписывается отладочным ключом ~/.android/debug.keystore)
cargo apk build -p pocket-chess-android --target x86_64-linux-android
adb install -r target/debug/apk/PocketChess.apk

# релиз (arm64 + x86_64), нужен ключ подписи
export CARGO_APK_RELEASE_KEYSTORE=~/Android/pocket-chess-release.jks
export CARGO_APK_RELEASE_KEYSTORE_PASSWORD=...
cargo apk build -p pocket-chess-android --release   # → target/release/apk/PocketChess.apk
```

Журнал приложения: `adb logcat -s PocketChess`. Паника пишется в `crash.log` во внутреннем
хранилище приложения.

## Ключ подписи и GitHub Actions

Android ставит обновление только поверх приложения, подписанного **тем же ключом**. Поэтому ключ
создаётся один раз и хранится как секрет репозитория:

```sh
keytool -genkeypair -keystore pocket-chess-release.jks -alias pocketchess -keyalg RSA -keysize 4096 \
  -validity 10000 -dname "CN=Pocket Chess"           # пароль хранилища и ключа — один и тот же
base64 -w0 pocket-chess-release.jks                  # → секрет ANDROID_KEYSTORE_BASE64
```

В GitHub: Settings → Secrets and variables → Actions → New repository secret:
`ANDROID_KEYSTORE_BASE64` (вывод base64) и `ANDROID_KEYSTORE_PASSWORD` (пароль).
Без них задача `android` в `release.yml` падает с понятной ошибкой, а остальные сборки всё равно
публикуются. Потеряете ключ — пользователям придётся удалить приложение и поставить заново; партии и друзья
хранятся на сервере, но вернуть профиль можно только по ключу профиля, сохранённому заранее.
Сделайте резервную копию `.jks` и пароля.

CI (`ci.yml`, задача `android`) на каждый push проверяет clippy для Android-кода и собирает APK.
