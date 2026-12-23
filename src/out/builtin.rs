//! Builtin display strings: the vanilla exe literals and printf formats that reach `SpriteEngine::RenderText` (10 §6).

// A builtin string; indices are into the original tables named on each table below.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Builtin {
    // Main menu descriptions (12 §2.2): top menu 0–8, option 0–9, key config 0–11.
    MenuTop(u8),
    MenuOption(u8),
    MenuKey(u8),
    // Player bomb names (14 §2): `chara` = row of bomb.rs SPECS (Reimu … Yuyuko), `last` = its last-spell slot.
    Bomb { chara: u8, last: bool },
    // 「ディゾルブスペル」 (14 §2.17) and the name-only 「リザレクション」 of ECL native 22 (07 §12).
    Dissolve,
    Resurrection,
    // 8 / 9 / 5 full-width '?' (16 §5.2, §6.3, §2.4).
    Unknown8,
    Unknown9,
    Unknown5,
    // Music-room warning line k (16 §5.3 step 3).
    MusicWarning(u8),
    // Spell practice screen 16 headers, screen 17 header, unlocked Last Word row (16 §6.4, §6.5).
    SpHeader,
    SpPercent,
    SpListHeader,
    SpWelcome,
    // Spell practice info lines 0, 1, 2, 4 and their pieces (16 §6.3).
    SpNoLine,
    SpOwnerLine,
    SpLast,
    SpDiff(u8),
    SpScoreLine,
    SpComment,
    Shot(u8),
    // Last Word unlock hint line `line` of card `card` 204–221 (16 §6.3).
    SpHint { card: u8, line: u8 },
    // Result card-list header and play-data lines (16 §2.4).
    ResultCards,
    StatsRunTime,
    StatsPlayTime,
    StatsPlayHeader,
    StatsRow,
    StatsClear,
    StatsContinue,
    StatsPractice,
}

impl Builtin {
    // Vanilla text (UTF-8 of the cp932 literal, or the exe printf format).
    pub fn text(self) -> &'static str {
        let i = |k: u8| usize::from(k);
        match self {
            Self::MenuTop(k) => DESCRIPTIONS[i(k)],
            Self::MenuOption(k) => OPTION_DESCRIPTIONS[i(k)],
            Self::MenuKey(k) => KEY_DESCRIPTIONS[i(k)],
            Self::Bomb { chara, last } => BOMB_NAMES[i(chara)][usize::from(last)],
            Self::Dissolve => "「ディゾルブスペル」",
            Self::Resurrection => "「リザレクション」",
            Self::Unknown8 => UNKNOWN8,
            Self::Unknown9 => UNKNOWN9,
            Self::Unknown5 => UNKNOWN5,
            Self::MusicWarning(k) => WARNING[i(k)],
            Self::SpHeader => "ステージ    取得/挑戦可能/総数（()内は全キャラ合計）",
            Self::SpPercent => "取得率　（キャラ別／総合）",
            Self::SpListHeader => "取得数/挑戦数（()内は本編での集計）",
            Self::SpWelcome => "挑戦者歓迎中！",
            Self::SpNoLine => "Ｎｏ．%s　　%s",
            Self::SpOwnerLine => "使用者  %s　　%s %s",
            Self::SpLast => "Last",
            Self::SpDiff(k) => DIFF_NAMES[i(k)],
            Self::SpScoreLine => "取得数/挑戦数[最高点]　%s　全主人公合計",
            Self::SpComment => "カードの補足",
            Self::Shot(k) => SHOT_NAMES[i(k)],
            Self::SpHint { card, line } => HINTS[i(card) - 204][i(line)],
            Self::ResultCards => "%3d/%3d（キャラ切り替え↓↑）",
            Self::StatsRunTime => "総起動時間   %.2d:%.2d:%.2d",
            Self::StatsPlayTime => "総プレイ時間 %.2d:%.2d:%.2d",
            Self::StatsPlayHeader => "プレイ回数　　　 　Easy 　Norm 　Hard 　Luna  Extra  Total",
            Self::StatsRow => "%s %6d %6d %6d %6d %6d %6d",
            Self::StatsClear => "クリア回数  　　",
            Self::StatsContinue => "コンティニュー  ",
            Self::StatsPractice => "プラクティス　  ",
        }
    }
}

// Top-menu item descriptions (12 §2.2 table).
const DESCRIPTIONS: [&str; 9] = [
    "ゲームを開始します",
    "エキストラステージを開始します",
    "敵にスペルカード戦をお願いします",
    "ステージを選択し、練習を開始します",
    "リプレイを鑑賞できます",
    "過去のスコアやスペルカードの取得歴を見られます",
    "音楽を聴けます",
    "各種設定できます",
    "いろいろと終了します",
];

// Option descriptions, table 0x4C8664 (12 §2.2).
const OPTION_DESCRIPTIONS: [&str; 10] = [
    "プレイヤーの初期数を変更します。（初期設定　３）",
    "画面の色数を変更します。３２ＢＩＴだと最も綺麗に表示されます。",
    "ＢＧＭの再生方法を変更します。（初期設定　ＷＡＶ）",
    "ＢＧＭの音量を調整します",
    "効果音の音量を調整します",
    "ウィンドウかフルスクリーンか選択します",
    "弾が多い場面でわざと処理落ちさせます(スコア、リプレイ記録不可)",
    "全て初期設定にします",
    "パッド操作のボタン配置を変更します",
    "おいそれと終了します",
];

// Key-config descriptions, table 0x4C8690 (12 §2.2).
const KEY_DESCRIPTIONS: [&str; 12] = [
    "ショット、決定ボタンを設定します",
    "ボム、キャンセルボタンを設定します",
    "低速移動ボタンを設定します",
    "メッセージスキップボタンを設定します",
    "ポーズボタンを設定します",
    "上移動ボタンを設定します",
    "下移動ボタンを設定します",
    "左移動ボタンを設定します",
    "右移動ボタンを設定します",
    "ショット押しっぱなしで低速移動になるようにします",
    "初期設定に戻します",
    "おおよそ終了します",
];

// Shot names 0x4C7F4C, padded to 8 full-width cells (docs/specs/data/spell_tables.md §5).
const SHOT_NAMES: [&str; 13] = [
    "霊夢＆紫　　　　",
    "魔理沙＆アリス　",
    "咲夜＆レミリア　",
    "妖夢＆幽々子　　",
    "博麗　霊夢　　　",
    "八雲　紫　　　　",
    "霧雨　魔理沙　　",
    "アリス・Ｍ　　　",
    "十六夜　咲夜　　",
    "レミリア・Ｓ　　",
    "魂魄　妖夢　　　",
    "西行寺　幽々子　",
    "全主人公合計　　",
];

// Difficulty names 0x4C8628 for info line 1 (16 §6.3).
const DIFF_NAMES: [&str; 6] = [
    "初月（イージー）",
    "三日月（ノーマル）",
    "上つ弓張（ハード）",
    "待宵（ルナティック）",
    "望月（エキストラ）",
    "極意（ラストワード）",
];

// Unlock hints 0x4C82C8 for ids 204–221, numbers already printed + 1 (16 §6.3).
const HINTS: [[&str; 2]; 18] = [
    [
        "挑戦可能条件：望月（エキストラ）をスペルカード７枚以上取得して",
        "　　　　　　　クリアする。",
    ],
    [
        "挑戦可能条件：通常モードFinalBを２キャラ以上クリアする。",
        "　　　　　　　難易度不問。",
    ],
    [
        "挑戦可能条件：通常モードFinalBを３キャラ以上クリアする。",
        "　　　　　　　難易度不問。",
    ],
    [
        "挑戦可能条件：スペルカードモードでスペルカードを50枚以上取得する。",
        "　　　　　　　全キャラ合計。",
    ],
    [
        "挑戦可能条件：通常モードFinalBを４キャラ以上クリアする。",
        "　　　　　　　難易度不問。",
    ],
    ["挑戦可能条件：No.138を取得する。", " "],
    [
        "挑戦可能条件：スペルカードモードでラストスペルを15枚以上取得する。",
        "　　　　　　　全キャラ合計。",
    ],
    [
        "挑戦可能条件：No.146,196を取得し",
        "　　　　　　　かつ、No.205を一度でも見る。",
    ],
    [
        "挑戦可能条件：No.209,210,211を一度でも見る。",
        "　　　　　　　取得の必要はない。",
    ],
    [
        "挑戦可能条件：No.206,207,208,212を一度でも見る。",
        "　　　　　　　取得の必要はない。",
    ],
    [
        "挑戦可能条件：魔理沙（単独使用）で三日月（ノーマル）の",
        "　　　　　　　スペルカードを全て取得。",
    ],
    [
        "挑戦可能条件：霊夢（単独使用）で上つ弓張（ハード）以上をクリア。",
        "　　　　　　　最終面はFinalBのみ。",
    ],
    [
        "挑戦可能条件：スペルカードモードでスペルカードを120枚以上取得する",
        "　　　　　　　全キャラ合計。",
    ],
    [
        "挑戦可能条件：通常モードFinalBを６キャラ以上クリアする。",
        "　　　　　　　",
    ],
    [
        "挑戦可能条件：望月（エキストラ）を３キャラ以上クリアする。",
        " ",
    ],
    [
        "挑戦可能条件：スペルカードモードでラストスペルを30枚以上取得する。",
        "　　　　　　　全キャラ合計。",
    ],
    [
        "挑戦可能条件：待宵（ルナティック）をクリアする。",
        "　　　　　　　コンティニュー可、使用キャラ不問。",
    ],
    [
        "挑戦可能条件：これ以外のラストワードを全て一度見る。",
        "　　　　　　　取得の必要はない。",
    ],
];

// 8 and 9 full-width '?' (16 §6.3); the 9-char one is string 0x4B9330.
const UNKNOWN8: &str = "？？？？？？？？";
const UNKNOWN9: &str = "？？？？？？？？？";

// Warning table 0x4C7AAC, shown for a comment of a track neither heard nor playing (16 §5.3); U+3000 is part of the
// strings, line 4 is a single U+3000 (not empty, so rendered).
const WARNING: [&str; 7] = [
    "＊＊＊注意＊＊＊",
    "　この曲はまだ、ゲーム中で流れておりません",
    "　自分でプレイする前に聴きたくない、コメントを見たくない、",
    "　という方は一刻も早くここから立ち去る事をお奨めします。",
    "　",
    "　（なお、ここで決定ボタンを押せば、他の曲と同様、",
    "　　曲の再生とコメント表示が行われますので、注意）",
];

const UNKNOWN5: &str = "？？？？？";


// Bomb / last-spell names per SPECS row (Reimu, Yukari, Marisa, Alice, Sakuya, Remilia, Youmu, Yuyuko), 14 §2.
const BOMB_NAMES: [[&str; 2]; 8] = [
    ["霊符「夢想妙珠」", "神霊「夢想封印　瞬」"],
    ["境符「四重結界」", "境界「永夜四重結界」"],
    ["恋符「マスタースパーク」", "魔砲「ファイナルスパーク」"],
    [
        "魔符「アーティフルサクリファイス」",
        "魔操「リターンイナニメトネス」",
    ],
    ["幻符「殺人ドール」", "幻葬「夜霧の幻影殺人鬼」"],
    ["紅符「不夜城レッド」", "紅魔「スカーレットデビル」"],
    ["人符「現世斬」", "人鬼「未来永劫斬」"],
    ["死符「ギャストリドリーム」", "死蝶「華胥の永眠」"],
];
