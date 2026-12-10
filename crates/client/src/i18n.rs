//! Russian and English UI strings.
//!
//! `T` lists every message; `tr(lang, T::X)` returns the text. Placeholders `{0}`, `{1}`
//! are filled with [`fmt`].

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    En,
    Ru,
}

impl Lang {
    pub fn detect() -> Lang {
        let loc = sys_locale::get_locale().unwrap_or_default().to_lowercase();
        if loc.starts_with("ru")
            || loc.starts_with("be")
            || loc.starts_with("uk")
            || loc.starts_with("kk")
        {
            Lang::Ru
        } else {
            Lang::En
        }
    }
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Ru => "Русский",
        }
    }
}

macro_rules! strings {
    ($($id:ident => $en:expr, $ru:expr;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[allow(clippy::upper_case_acronyms)]
        pub enum T { $($id,)* }
        pub fn tr(lang: Lang, t: T) -> &'static str {
            match lang {
                Lang::En => match t { $(T::$id => $en,)* },
                Lang::Ru => match t { $(T::$id => $ru,)* },
            }
        }
        #[cfg(test)]
        pub const ALL_KEYS: &[T] = &[$(T::$id,)*];
    };
}

/// Replaces `{0}`, `{1}`... with the arguments.
pub fn fmt(s: &str, args: &[&str]) -> String {
    let mut out = s.to_string();
    for (i, a) in args.iter().enumerate() {
        out = out.replace(&format!("{{{i}}}"), a);
    }
    out
}

strings! {
    AppName => "Pocket Chess", "Pocket Chess";
    // navigation
    NavHome => "Home", "Главная";
    NavPlay => "Rooms", "Комнаты";
    NavGames => "My games", "Мои партии";
    NavFriends => "Friends", "Друзья";
    NavHistory => "History", "История";
    NavSettings => "Settings", "Настройки";
    Back => "Back", "Назад";
    // onboarding
    WelcomeTitle => "Chess with friends, on the side", "Шахматы с друзьями — между делом";
    WelcomeText => "Pick a name and connect to a server. No e-mail, no password.", "Укажите имя и подключитесь к серверу. Без почты и паролей.";
    YourName => "Your name", "Ваше имя";
    ServerAddress => "Server address", "Адрес сервера";
    ServerHint => "e.g. chess.example.com or 192.168.1.10:7878", "например, chess.example.com или 192.168.1.10:7878";
    Continue => "Continue", "Продолжить";
    RestoreProfile => "I have a profile key", "У меня есть ключ профиля";
    NewProfile => "Create a new profile", "Создать новый профиль";
    ProfileKey => "Profile key", "Ключ профиля";
    ProfileKeyHint => "Paste the key from Settings on your other device", "Вставьте ключ из настроек на другом устройстве";
    InvalidName => "Name must be 1–24 characters", "Имя: от 1 до 24 символов";
    InvalidServer => "Enter a valid server address", "Введите корректный адрес сервера";
    Connecting => "Connecting…", "Подключение…";
    // connection
    Online => "Online", "В сети";
    Offline => "Offline", "Не в сети";
    ConnConnected => "Connected", "Подключено";
    ConnConnecting => "Connecting…", "Подключение…";
    ConnRetrying => "No connection, retrying in {0} s", "Нет связи, повтор через {0} с";
    ConnFailed => "Connection failed", "Ошибка подключения";
    RetryNow => "Retry now", "Повторить";
    KeyRejected => "The server does not know this profile key.", "Сервер не знает этот ключ профиля.";
    ProtocolMismatch => "The server version is incompatible with this app.", "Версия сервера несовместима с приложением.";
    // home
    Hello => "Hi, {0}", "Привет, {0}";
    QuickPlay => "Start a game", "Новая игра";
    CreateRoom => "Create room", "Создать комнату";
    JoinByCode => "Join by code", "Войти по коду";
    InviteCode => "Invite code", "Код приглашения";
    Join => "Join", "Войти";
    YourTurnGames => "Your move", "Ваш ход";
    WaitingGames => "Opponent's move", "Ход соперника";
    NoActiveGames => "No active games. Create a room and send the code to a friend.", "Активных партий нет. Создайте комнату и отправьте код другу.";
    Invitations => "Invitations", "Приглашения";
    InvitesYou => "{0} invites you to play", "{0} приглашает сыграть";
    Accept => "Accept", "Принять";
    Decline => "Decline", "Отклонить";
    // rooms
    PublicRooms => "Open rooms", "Открытые комнаты";
    NoPublicRooms => "No open rooms right now.", "Сейчас нет открытых комнат.";
    MyRooms => "My rooms", "Мои комнаты";
    WaitingForOpponent => "Waiting for an opponent", "Ожидание соперника";
    Close => "Close", "Закрыть";
    CopyInvite => "Copy invite", "Копировать приглашение";
    Copied => "Copied to clipboard", "Скопировано";
    Public => "Public", "Публичная";
    Private => "Private", "Приватная";
    Unlimited => "No clock", "Без часов";
    PlaysAs => "plays {0}", "играет {0}";
    YourRoom => "Your room", "Ваша комната";
    InviteText => "Play chess with me in Pocket Chess! Server: {0} · Code: {1}", "Сыграем в шахматы в Pocket Chess! Сервер: {0} · Код: {1}";
    ReservedFor => "for {0}", "для {0}";
    // create room
    NewRoomTitle => "New room", "Новая комната";
    Visibility => "Who can join", "Кто может войти";
    PublicDesc => "Listed in open rooms", "Видна в списке комнат";
    PrivateDesc => "Only with the invite code", "Только по коду приглашения";
    YourColor => "Your color", "Ваш цвет";
    White => "White", "Белые";
    Black => "Black", "Чёрные";
    RandomColor => "Random", "Случайно";
    TimeControl => "Time control", "Контроль времени";
    Custom => "Custom", "Свой";
    Minutes => "Minutes", "Минуты";
    IncrementSec => "Increment, s", "Добавка, с";
    CreateAndWait => "Create room", "Создать комнату";
    Cancel => "Cancel", "Отмена";
    CorrespondenceHint => "Move whenever you like — the game waits for days.", "Ходите когда удобно — партия может длиться днями.";
    // game
    YourMove => "Your move", "Ваш ход";
    TheirMove => "{0} is thinking", "Ходит {0}";
    WhiteToMove => "White to move", "Ход белых";
    BlackToMove => "Black to move", "Ход чёрных";
    Resign => "Resign", "Сдаться";
    ConfirmResign => "Resign this game?", "Сдать партию?";
    OfferDraw => "Offer draw", "Предложить ничью";
    DrawShort => "Draw", "Ничья";
    Paste => "Paste", "Вставить";
    DrawOnBoard => "Draw arrows and marks", "Рисовать стрелки и отметки";
    PremovesSetting => "Premoves (move during the opponent's turn)", "Премувы (ход во время хода соперника)";
    BoardDrawingHint => "Right click marks a square, right drag draws an arrow; Shift, Ctrl and Alt change the colour. A left click clears the drawing; a right click cancels premoves.", "Правый клик отмечает клетку, перетаскивание правой кнопкой рисует стрелку; Shift, Ctrl и Alt меняют цвет. Левый клик стирает рисунок, правый клик отменяет премувы.";
    BoardDrawingHintMobile => "The pencil under the board switches touches to drawing marks and arrows. Tapping an empty square cancels premoves.", "Карандаш под доской переключает касания на рисование отметок и стрелок. Касание пустой клетки отменяет премувы.";
    OnTopUnsupported => "Wayland does not let apps keep a window on top; use your desktop's window menu.", "Wayland не позволяет приложениям держать окно поверх других; используйте меню окна вашего рабочего стола.";
    CopyKey => "Copy key", "Копировать ключ";
    MoveNumber => "move {0}", "ход {0}";
    DrawOffered => "Draw offered", "Ничья предложена";
    OpponentOffersDraw => "{0} offers a draw", "{0} предлагает ничью";
    ClaimDraw => "Claim draw", "Потребовать ничью";
    Rematch => "Rematch", "Реванш";
    RematchOffered => "Rematch offered", "Реванш предложен";
    OpponentOffersRematch => "{0} wants a rematch", "{0} предлагает реванш";
    OpenRematch => "Open new game", "Открыть новую партию";
    FlipBoard => "Flip board", "Перевернуть доску";
    CopyFen => "Copy FEN", "Копировать FEN";
    CopyPgn => "Copy PGN", "Копировать PGN";
    SavePgn => "Save PGN", "Сохранить PGN";
    Saved => "Saved: {0}", "Сохранено: {0}";
    Moves => "Moves", "Ходы";
    NoMovesYet => "No moves yet", "Ходов пока нет";
    MoreActions => "More", "Ещё";
    ViewFull => "Full view", "Полный режим";
    ViewCompact => "Compact view", "Компактный режим";
    ViewMini => "Mini view", "Мини-режим";
    AlwaysOnTop => "Always on top", "Поверх всех окон";
    BackToLive => "Back to current position", "К текущей позиции";
    ResultWhiteWins => "White won", "Победа белых";
    ResultBlackWins => "Black won", "Победа чёрных";
    ResultDraw => "Draw", "Ничья";
    YouWon => "You won", "Вы победили";
    YouLost => "You lost", "Вы проиграли";
    ReasonCheckmate => "checkmate", "мат";
    ReasonResignation => "resignation", "сдача";
    ReasonTimeout => "time out", "время вышло";
    ReasonStalemate => "stalemate", "пат";
    ReasonAgreement => "by agreement", "по соглашению";
    ReasonThreefold => "threefold repetition", "троекратное повторение";
    ReasonFivefold => "fivefold repetition", "пятикратное повторение";
    ReasonFifty => "50-move rule", "правило 50 ходов";
    ReasonSeventyFive => "75-move rule", "правило 75 ходов";
    ReasonDead => "insufficient material", "недостаточно материала";
    ReasonTimeoutDraw => "time out, insufficient material", "время вышло, недостаточно материала";
    ReasonAborted => "aborted", "прервана";
    GameNotFound => "Game not available", "Партия недоступна";
    Loading => "Loading…", "Загрузка…";
    IllegalMove => "Illegal move", "Недопустимый ход";
    MoveRejected => "Move not accepted: {0}", "Ход не принят: {0}";
    Promote => "Promote to", "Превратить в";
    OpponentOnline => "online", "в сети";
    OpponentOffline => "offline", "не в сети";
    You => "You", "Вы";
    Check => "Check", "Шах";
    // games list
    ActiveGames => "Active games", "Активные партии";
    MoveN => "move {0}", "ход {0}";
    VsName => "vs {0}", "против {0}";
    Open => "Open", "Открыть";
    // friends
    FriendsTitle => "Friends", "Друзья";
    YourFriendCode => "Your friend code", "Ваш код для друзей";
    AddFriend => "Add friend", "Добавить друга";
    FriendCode => "Friend code", "Код друга";
    Add => "Add", "Добавить";
    NoFriends => "No friends yet. Share your code or add someone by theirs.", "Друзей пока нет. Поделитесь своим кодом или добавьте друга по его коду.";
    RequestSent => "Request sent", "Запрос отправлен";
    WantsToBeFriends => "wants to be friends", "хочет добавить вас в друзья";
    Invite => "Invite", "Пригласить";
    InviteSent => "Invitation sent to {0}", "Приглашение отправлено: {0}";
    Remove => "Remove", "Удалить";
    RecentOpponents => "Recent opponents", "Недавние соперники";
    Pending => "Pending", "Ожидает";
    // history
    HistoryTitle => "Finished games", "Завершённые партии";
    NoHistory => "Finished games will appear here.", "Здесь появятся завершённые партии.";
    LoadMore => "Load more", "Загрузить ещё";
    Replay => "Replay", "Просмотр";
    Win => "Win", "Победа";
    Loss => "Loss", "Поражение";
    // settings
    SettingsTitle => "Settings", "Настройки";
    Profile => "Profile", "Профиль";
    Save => "Save", "Сохранить";
    Server => "Server", "Сервер";
    Reconnect => "Reconnect", "Переподключиться";
    ShowKey => "Show profile key", "Показать ключ профиля";
    HideKey => "Hide", "Скрыть";
    KeyWarning => "Anyone with this key can play as you. Use it to move your profile to another device.", "Кто знает ключ, может играть от вашего имени. Используйте его для переноса профиля на другое устройство.";
    RotateKey => "Generate new key", "Создать новый ключ";
    KeyRotated => "New key generated. The old key no longer works.", "Создан новый ключ. Старый больше не действует.";
    SignOut => "Use another profile", "Сменить профиль";
    SignOutWarn => "Save your profile key first, or this profile will be lost.", "Сначала сохраните ключ профиля, иначе профиль будет утерян.";
    Appearance => "Appearance", "Оформление";
    Theme => "Theme", "Тема";
    ThemeSystem => "System", "Системная";
    ThemeLight => "Light", "Светлая";
    ThemeDark => "Dark", "Тёмная";
    Language => "Language", "Язык";
    BoardColors => "Board", "Доска";
    BoardWalnut => "Walnut", "Орех";
    BoardForest => "Forest", "Лес";
    BoardOcean => "Ocean", "Океан";
    BoardSlate => "Slate", "Графит";
    ShowCoords => "Show coordinates", "Показывать координаты";
    ShowLegal => "Show legal moves", "Подсвечивать допустимые ходы";
    ShowLastMove => "Highlight last move", "Подсвечивать последний ход";
    Animations => "Animate pieces", "Анимация фигур";
    ConfirmResignSetting => "Confirm before resigning", "Подтверждать сдачу";
    SoundAndNotifications => "Sound & notifications", "Звук и уведомления";
    Sounds => "Sounds", "Звуки";
    Volume => "Volume", "Громкость";
    Notifications => "System notifications", "Системные уведомления";
    DoNotDisturb => "Do not disturb", "Не беспокоить";
    DndHint => "No sounds or notifications until turned off", "Без звуков и уведомлений, пока режим включён";
    FlashTaskbar => "Highlight the taskbar icon on your move", "Подсвечивать значок на панели задач при вашем ходе";
    TestNotification => "Test", "Проверить";
    TestNotificationBody => "Notifications work.", "Уведомления работают.";
    Window => "Window", "Окно";
    ViewModeLabel => "View mode", "Режим отображения";
    CloseToTray => "Keep running in the tray when closed", "При закрытии сворачивать в трей";
    TrayUnavailable => "System tray is not available on this desktop", "Системный трей недоступен в этом окружении";
    HideUnsupported => "This window system cannot hide windows; closing quits", "Эта оконная система не умеет скрывать окна; закрытие завершит приложение";
    Hotkeys => "Keyboard shortcuts", "Горячие клавиши";
    PressKey => "Press a key…", "Нажмите клавишу…";
    ResetDefaults => "Reset to defaults", "Сбросить";
    About => "About", "О программе";
    HkCycleMode => "Cycle view mode", "Переключить режим";
    HkModeFull => "Full view", "Полный режим";
    HkModeCompact => "Compact view", "Компактный режим";
    HkModeMini => "Mini view", "Мини-режим";
    HkAlwaysOnTop => "Always on top", "Поверх всех окон";
    HkFlip => "Flip board", "Перевернуть доску";
    HkPrev => "Previous move", "Предыдущий ход";
    HkNext => "Next move", "Следующий ход";
    HkFirst => "First move", "Начало партии";
    HkLast => "Last move", "Последний ход";
    HkBack => "Back / close", "Назад / закрыть";
    // notifications
    NotifYourMove => "{0} played {1}. Your move.", "{0}: {1}. Ваш ход.";
    NotifGameOver => "Game over: {0}", "Партия окончена: {0}";
    NotifJoined => "{0} joined your room", "{0} вошёл в вашу комнату";
    NotifInvite => "{0} invites you to play", "{0} приглашает вас сыграть";
    NotifDraw => "{0} offers a draw", "{0} предлагает ничью";
    NotifRematch => "{0} wants a rematch", "{0} предлагает реванш";
    NotifFriendRequest => "{0} wants to add you as a friend", "{0} хочет добавить вас в друзья";
    NotifInviteDeclined => "{0} declined your invitation", "{0} отклонил приглашение";
    ShowWindow => "Show Pocket Chess", "Открыть Pocket Chess";
    Quit => "Quit", "Выход";
    // errors
    ErrNotFound => "not found", "не найдено";
    ErrForbidden => "not allowed", "недоступно";
    ErrConflict => "conflict", "конфликт";
    ErrRateLimited => "too many requests, slow down", "слишком много запросов";
    ErrInternal => "server error", "ошибка сервера";
    ErrOther => "request failed", "запрос не выполнен";
    NotConnected => "Not connected to the server", "Нет подключения к серверу";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_strings_present_and_placeholders_match() {
        for &k in ALL_KEYS {
            let en = tr(Lang::En, k);
            let ru = tr(Lang::Ru, k);
            assert!(!en.is_empty() && !ru.is_empty(), "{k:?}");
            for i in 0..3 {
                let p = format!("{{{i}}}");
                assert_eq!(
                    en.contains(&p),
                    ru.contains(&p),
                    "placeholder {p} mismatch in {k:?}"
                );
            }
        }
        assert_eq!(fmt("{0} vs {1}", &["a", "b"]), "a vs b");
    }
}
