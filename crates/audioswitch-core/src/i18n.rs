use crate::config::LanguagePref;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    ZhCn,
    Ja,
    Ko,
}

impl Lang {
    pub fn resolve(pref: LanguagePref) -> Lang {
        match pref {
            LanguagePref::System => Lang::from_locale(&system_locale()),
            LanguagePref::En => Lang::En,
            LanguagePref::ZhCn => Lang::ZhCn,
            LanguagePref::Ja => Lang::Ja,
            LanguagePref::Ko => Lang::Ko,
        }
    }

    pub fn from_locale(locale: &str) -> Lang {
        let l = locale.to_ascii_lowercase();
        if l.starts_with("zh") {
            Lang::ZhCn
        } else if l.starts_with("ja") {
            Lang::Ja
        } else if l.starts_with("ko") {
            Lang::Ko
        } else {
            Lang::En
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::ZhCn => "zh-CN",
            Lang::Ja => "ja",
            Lang::Ko => "ko",
        }
    }

    fn index(&self) -> usize {
        match self {
            Lang::En => 1,
            Lang::ZhCn => 2,
            Lang::Ja => 3,
            Lang::Ko => 4,
        }
    }
}

pub fn system_locale() -> String {
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::GetUserDefaultLocaleName;
        let mut buf = [0u16; 85];
        let len = unsafe { GetUserDefaultLocaleName(&mut buf) };
        if len > 0 {
            return String::from_utf16_lossy(&buf[..(len as usize).saturating_sub(1)]);
        }
    }
    "en-US".to_string()
}

pub fn tr(lang: Lang, key: &str) -> &'static str {
    for row in STRINGS {
        if row[0] == key {
            return row[lang.index()];
        }
    }
    // Unknown keys are visible in development builds but never panic.
    Box::leak(format!("[{key}]").into_boxed_str())
}

/// Convenience helper: `tr(lang, "key")` with the language fixed.
pub fn t(lang: Lang) -> impl Fn(&str) -> &'static str {
    move |key| tr(lang, key)
}

static STRINGS: &[&[&str; 5]] = &[
    &["app.name", "AudioSwitch", "AudioSwitch", "AudioSwitch", "AudioSwitch"],
    &["tray.output", "Output", "输出", "出力", "출력"],
    &["tray.input", "Input", "输入", "入力", "입력"],
    &["tray.open_main", "Open Main Window", "打开主界面", "メイン画面を開く", "기본 창 열기"],
    &["tray.exit", "Exit", "退出", "終了", "종료"],
    &["nav.general", "General", "通用", "一般", "일반"],
    &["nav.devices", "Devices", "设备", "デバイス", "장치"],
    &["nav.hotkeys", "Hotkeys", "快捷键", "ショートカット", "단축키"],
    &["nav.about", "About", "关于", "について", "정보"],
    &["general.language", "Language", "语言", "言語", "언어"],
    &["lang.system", "Follow System", "跟随系统", "システムに従う", "시스템 설정 따르기"],
    &["lang.en", "English", "English", "English", "English"],
    &["lang.zh", "简体中文", "简体中文", "简体中文", "简体中文"],
    &["lang.ja", "日本語", "日本語", "日本語", "日本語"],
    &["lang.ko", "한국어", "한국어", "한국어", "한국어"],
    &["general.section.appearance", "Appearance", "外观", "外観", "모양"],
    &["general.section.behavior", "Behavior", "行为", "動作", "동작"],
    &["general.autostart", "Launch at startup", "开机启动", "スタートアップに登録", "시작 시 실행"],
    &[
        "general.autostart_hint",
        "Start AudioSwitch automatically when you sign in.",
        "登录 Windows 后自动启动 AudioSwitch。",
        "Windows へのサインイン時に AudioSwitch を自動で起動します。",
        "Windows에 로그인하면 AudioSwitch를 자동으로 시작합니다.",
    ],
    &[
        "general.start_minimized",
        "Start minimized to tray",
        "启动时最小化到托盘",
        "トレイに最小化して起動",
        "트레이로 최소화하여 시작",
    ],
    &["general.theme", "Theme", "主题", "テーマ", "테마"],
    &["theme.system", "Follow System", "跟随系统", "システムに従う", "시스템 설정 따르기"],
    &["theme.light", "Light", "浅色", "ライト", "라이트"],
    &["theme.dark", "Dark", "深色", "ダーク", "다크"],
    &["general.auto_switch", "Auto-switch devices", "自动切换设备", "デバイスを自動切替", "장치 자동 전환"],
    &[
        "general.auto_switch_hint",
        "Switch to a device when it connects, and fall back when it disconnects.",
        "设备连上时自动切换，断开时自动回退。",
        "デバイス接続時に切り替え、切断時に元へ戻します。",
        "장치가 연결되면 전환하고, 연결이 끊기면 이전 장치로 되돌립니다.",
    ],
    &["general.osd", "Show switch notification", "显示切换提示", "切替通知を表示", "전환 알림 표시"],
    &[
        "general.saved_hint",
        "Changes are saved automatically",
        "更改自动保存",
        "変更は自動的に保存されます",
        "변경 사항은 자동으로 저장됩니다",
    ],
    &["devices.current_output", "Current output", "当前输出", "現在の出力", "현재 출력"],
    &["devices.current_input", "Current input", "当前输入", "現在の入力", "현재 입력"],
    &["devices.output", "Output devices", "输出设备", "出力デバイス", "출력 장치"],
    &["devices.input", "Input devices", "输入设备", "入力デバイス", "입력 장치"],
    &["devices.mode.auto", "Auto", "自动", "自動", "자동"],
    &["devices.mode.prefer", "Prefer", "优先", "優先", "우선"],
    &["devices.mode.ignore", "Ignore", "忽略", "無視", "무시"],
    &["devices.show_hfp", "Show Bluetooth hands-free output (HFP)", "显示蓝牙免提输出（HFP）", "Bluetooth ハンズフリー出力 (HFP) を表示", "Bluetooth 핸즈프리 출력(HFP) 표시"],
    &["devices.none", "No devices found", "未找到设备", "デバイスが見つかりません", "장치를 찾을 수 없습니다"],
    &["devices.badge.default", "Default", "当前默认", "既定", "기본값"],
    &["devices.badge.hfp", "Hands-free", "免提", "ハンズフリー", "핸즈프리"],
    &["devices.badge.bluetooth", "Bluetooth", "蓝牙", "Bluetooth", "블루투스"],
    &["devices.refresh", "Refresh", "刷新", "更新", "새로고침"],
    &["devices.move_up", "Move up", "上移", "上へ移動", "위로 이동"],
    &["devices.move_down", "Move down", "下移", "下へ移動", "아래로 이동"],
    &[
        "devices.hint",
        "Auto: switch when the device connects. Prefer: always wins while connected. Ignore: skipped by auto-switch and hotkey cycling. The up/down arrows only change hotkey and tray-menu cycle order — they do not affect disconnect fallback.",
        "自动：设备连上时自动切换。优先：连接期间总是优先使用。忽略：不参与自动切换和快捷键循环。上下箭头只调整快捷键/托盘的循环顺序，不影响断开后的回退。",
        "自動：接続時に切替。優先：接続中は常に優先。無視：自動切替とショートカット巡回の対象外。上下矢印はショートカットとトレイメニューの巡回順のみを変更し、切断時のフォールバックには影響しません。",
        "자동: 연결 시 전환. 우선: 연결 중 항상 우선. 무시: 자동 전환 및 단축키 순환에서 제외. 위/아래 화살표는 단축키와 트레이 메뉴 순환 순서만 바꾸며, 연결 해제 시 폴백에는 영향을 주지 않습니다.",
    ],
    &["hotkeys.output_next", "Next output device", "下一个输出设备", "次の出力デバイス", "다음 출력 장치"],
    &["hotkeys.output_prev", "Previous output device", "上一个输出设备", "前の出力デバイス", "이전 출력 장치"],
    &["hotkeys.input_next", "Next input device", "下一个输入设备", "次の入力デバイス", "다음 입력 장치"],
    &["hotkeys.input_prev", "Previous input device", "上一个输入设备", "前の入力デバイス", "이전 입력 장치"],
    &["hotkeys.press", "Press a key combination…", "请按下组合键…", "キーを押してください…", "키를 누르세요…"],
    &["hotkeys.cancel", "Cancel", "取消", "キャンセル", "취소"],
    &["hotkeys.reset", "Reset to defaults", "恢复默认", "既定に戻す", "기본값으로 복원"],
    &[
        "hotkeys.conflict",
        "In use by another app — choose another",
        "已被其他程序占用，请更换",
        "他のアプリで使用中です。別のキーを選択してください",
        "다른 앱에서 사용 중입니다. 다른 키를 선택하세요",
    ],
    &[
        "hotkeys.invalid",
        "Include at least one modifier key",
        "请至少包含一个修饰键",
        "修飾キーを1つ以上含めてください",
        "보조 키를 하나 이상 포함하세요",
    ],
    &["hotkeys.duplicate", "Duplicate hotkey", "快捷键重复", "ショートカットが重複しています", "단축키가 중복됩니다"],
    &[
        "hotkeys.hint",
        "Click a shortcut to record a new one. Esc cancels.",
        "点击快捷键后按下新组合键，Esc 取消。",
        "ショートカットをクリックして新しいキーを入力します。Esc でキャンセル。",
        "단축키를 클릭한 뒤 새 키 조합을 누르세요. Esc로 취소합니다.",
    ],
    &[
        "about.description",
        "A lightweight tool that switches Windows audio input and output devices automatically.",
        "自动切换 Windows 音频输入与输出设备的轻量工具。",
        "Windows のオーディオ入出力デバイスを自動で切り替える軽量ツールです。",
        "Windows 오디오 입력 및 출력 장치를 자동으로 전환하는 가벼운 도구입니다.",
    ],
    &["about.version", "Version", "版本", "バージョン", "버전"],
    &["about.license", "License", "许可证", "ライセンス", "라이선스"],
    &["about.source", "Source code", "源代码", "ソースコード", "소스 코드"],
    &["about.built_with", "Built with Rust and GPUI", "使用 Rust 与 GPUI 构建", "Rust と GPUI で構築", "Rust 및 GPUI로 제작"],
    &[
        "devices.auto_off_notice",
        "Auto-switch is turned off in General.",
        "自动切换已在“通用”页关闭。",
        "自動切替は「一般」でオフになっています。",
        "자동 전환이 일반 탭에서 꺼져 있습니다.",
    ],
    &["general.always_on_top", "Always on top", "置顶窗口", "常に最前面", "항상 위에 고정"],
    &[
        "general.always_on_top_hint",
        "Keep the settings window above other windows.",
        "让设置窗口始终显示在其他窗口之上。",
        "設定ウィンドウを他のウィンドウより常に前面に表示します。",
        "설정 창을 다른 창 위에 항상 표시합니다.",
    ],
    &["nav.guide", "How It Works", "功能说明", "使い方", "사용 안내"],
    &[
        "devices.show_hfp_hint",
        "Bluetooth headsets expose a stereo (A2DP) output and a phone-quality hands-free (HFP) output. HFP output is hidden by default to avoid selecting the low-quality channel. Headset microphones are always shown.",
        "蓝牙耳机会同时提供立体声（A2DP）和通话音质（HFP）两个播放端点。默认隐藏 HFP 播放端点，避免误选低音质通道；耳机麦克风不受影响，始终显示。",
        "Bluetooth ヘッドセットはステレオ (A2DP) と通話品質のハンズフリー (HFP) の 2 つの出力を持ちます。低音質の HFP 出力は既定で非表示です。マイクは常に表示されます。",
        "Bluetooth 헤드셋은 스테레오(A2DP)와 통화 품질의 핸즈프리(HFP) 출력을 함께 제공합니다. 저음질 HFP 출력은 기본적으로 숨겨지며, 마이크는 항상 표시됩니다.",
    ],
    &[
        "guide.subtitle",
        "What AudioSwitch does and how each setting behaves.",
        "AudioSwitch 的工作方式与各项设置的含义。",
        "AudioSwitch の動作と各設定の意味を説明します。",
        "AudioSwitch의 동작 방식과 각 설정의 의미를 설명합니다.",
    ],
    &["guide.auto_title", "Automatic switching", "自动切换", "自動切替", "자동 전환"],
    &[
        "guide.auto_body",
        "Only device connect and disconnect events trigger automatic switching. When a device connects, it becomes the default output/input (a connected Prefer device wins instead). When the current default device disconnects, audio falls back to the most recently used device that is still online. Starting the app, waking from sleep, or changing the default in Windows Settings never triggers a switch — external changes only show a notification.",
        "只有设备连接/断开事件才会触发自动切换：新设备连上时自动切过去（若已有“优先”设备在线，则切到优先设备）；当前默认设备断开时，回退到最近使用过且仍在线的设备。启动程序、睡眠唤醒、在 Windows 设置里手动改默认设备都不会触发自动切换，只弹提示。",
        "自動切替はデバイスの接続・切断イベントでのみ動作します。新しいデバイスが接続されると既定デバイスになります（接続中の「優先」デバイスがあればそちらが勝ちます）。現在の既定デバイスが切断されると、最近使用したオンラインのデバイスへ戻ります。アプリ起動、スリープ復帰、Windows 設定での手動変更は切替を起こさず、通知のみ表示します。",
        "자동 전환은 장치 연결/해제 이벤트에서만 동작합니다. 새 장치가 연결되면 기본 장치가 됩니다(연결 중인 '우선' 장치가 있으면 우선 장치가 이깁니다). 현재 기본 장치가 해제되면 최근에 사용한 온라인 장치로 되돌아갑니다. 앱 시작, 절전 복귀, Windows 설정에서의 수동 변경은 자동 전환을 일으키지 않고 알림만 표시합니다.",
    ],
    &["guide.rules_title", "Rules: Auto / Prefer / Ignore", "三种规则：自动 / 优先 / 忽略", "3 つのルール：自動 / 優先 / 無視", "세 가지 규칙: 자동 / 우선 / 무시"],
    &[
        "guide.rules_body",
        "Auto (default): becomes the default when it connects. Prefer: while connected it always wins — if a Prefer device is online, plugging in another device will still switch to the Prefer one. Ignore: never auto-switched and hidden from hotkey/tray cycling, but you can still pick it in Windows Settings. Example: set Bluetooth headphones to Prefer and an HDMI monitor to Ignore.",
        "自动（默认）：连上时切过去。优先：只要它在连接状态就总是使用它，即使同时插入其他设备也会切回优先设备。忽略：不自动切换，也不出现在快捷键和托盘的循环列表中，但仍可在 Windows 设置里手动选择。例子：蓝牙耳机设为“优先”，HDMI 显示器设为“忽略”。",
        "自動（既定）：接続時に既定になります。優先：接続中は常に優先され、他のデバイスを接続しても優先デバイスに切り替わります。無視：自動切替の対象外で、ショートカットやトレイの巡回にも表示されません（Windows 設定からは選択可能）。例：Bluetooth ヘッドセットを「優先」、HDMI モニターを「無視」に設定。",
        "자동(기본): 연결 시 기본 장치가 됩니다. 우선: 연결 중에는 항상 우선이며, 다른 장치를 연결해도 우선 장치로 전환됩니다. 무시: 자동 전환 대상이 아니고 단축키/트레이 순환에도 표시되지 않지만 Windows 설정에서는 선택할 수 있습니다. 예: Bluetooth 헤드셋은 '우선', HDMI 모니터는 '무시'로 설정.",
    ],
    &["guide.order_title", "Order and disconnect fallback", "排序与断开回退", "並び順と切断時のフォールバック", "순서와 연결 해제 시 폴백"],
    &[
        "guide.order_body",
        "The up/down arrows only decide the cycle order used by hotkeys and the tray menu. They do not change where audio goes when a device disconnects — fallback always follows your most recent usage: if you were on Bluetooth headphones and turn them off, audio returns to the device you used right before them; if that one is offline too, it keeps walking back through history. If nothing eligible remains, the app leaves the choice to Windows.",
        "上下箭头只决定快捷键和托盘菜单的循环顺序，不决定断开后切到哪里。断开回退永远按“最近使用”记录：比如你正用蓝牙耳机，关闭耳机后回到用耳机之前的那台在线设备；如果它也不在线，就继续往前找。若没有任何合适设备，则不干预，交给 Windows 处理。",
        "上下矢印はショートカットとトレイメニューの巡回順だけを決めます。切断時の行き先は「最近使用した順」で決まります：Bluetooth ヘッドセットを使っていて電源を切ると、その直前まで使っていたオンラインのデバイスに戻ります。それもオフラインならさらに前へ遡ります。対象がなければ Windows に任せます。",
        "위/아래 화살표는 단축키와 트레이 메뉴의 순환 순서만 결정합니다. 연결 해제 시 어디로 갈지는 항상 최근 사용 기록을 따릅니다. Bluetooth 헤드셋을 쓰다가 끄면 바로 직전에 쓰던 온라인 장치로 돌아가고, 그 장치도 오프라인이면 계속 이전 기록을 거슬러 올라갑니다. 적합한 장치가 없으면 Windows에 맡깁니다.",
    ],
    &["guide.hotkey_title", "Hotkeys and notifications", "快捷键与提示", "ショートカットと通知", "단축키와 알림"],
    &[
        "guide.hotkey_body",
        "Hotkeys cycle output and input independently through the devices in your list order, skipping ignored and offline devices. Every change of the current output or input — from a hotkey, the tray menu, an automatic switch, or another program — shows a notification on the monitor with the cursor.",
        "快捷键按设备列表顺序分别循环输出和输入，自动跳过已忽略和离线的设备。只要当前输出或输入设备发生变化——无论是快捷键、托盘菜单、自动切换，还是其他程序/系统设置改的——都会在鼠标所在显示器弹出提示。",
        "ショートカットはリスト順に出力と入力を別々に巡回し、無視されたデバイスとオフラインのデバイスを飛ばします。現在の出力・入力が変化すると、ショートカット、トレイメニュー、自動切替、他のプログラムのいずれであっても、カーソルのあるモニターに通知を表示します。",
        "단축키는 목록 순서대로 출력과 입력을 각각 순환하며 무시된 장치와 오프라인 장치를 건너뜁니다. 현재 출력/입력 장치가 바뀔 때마다 단축키, 트레이 메뉴, 자동 전환, 다른 프로그램 등 어떤 원인이든 커서가 있는 모니터에 알림을 표시합니다.",
    ],
    &["guide.hfp_title", "Bluetooth hands-free (HFP) endpoints", "蓝牙免提（HFP）端点", "Bluetooth ハンズフリー (HFP) 端点", "Bluetooth 핸즈프리(HFP) 엔드포인트"],
    &[
        "guide.hfp_body",
        "A Bluetooth headset usually appears twice in Windows: a stereo A2DP output for music, and a hands-free HFP endpoint for calls with much lower audio quality. For output, the HFP endpoint is hidden by default so auto-switch and hotkey cycling never pick the phone-quality channel; turn on Show Bluetooth hands-free output if you really need it. For input, the HFP endpoint is the headset microphone, so it is always available.",
        "蓝牙耳机在 Windows 里通常会出现两次：音乐用的立体声 A2DP 输出，以及音质明显更低的免提 HFP 端点（用于通话）。输出方向默认隐藏 HFP 端点，避免自动切换或快捷键循环选到低音质通道；确实需要时可在“设备”页打开“显示蓝牙免提输出（HFP）”。输入方向 HFP 端点就是耳机麦克风，所以始终可选。",
        "Bluetooth ヘッドセットは Windows に通常 2 回表示されます：音楽用のステレオ A2DP 出力と、通話用で音質が大きく劣るハンズフリー HFP 端点です。出力では HFP を既定で非表示にし、自動切替やショートカット巡回が低音質チャンネルを選ばないようにしています。必要なら「デバイス」で HFP 出力の表示をオンにできます。入力の HFP 端点はヘッドセットのマイクそのものなので常に選択可能です。",
        "Bluetooth 헤드셋은 Windows에 보통 두 번 나타납니다: 음악용 스테레오 A2DP 출력과 통화용으로 음질이 훨씬 낮은 핸즈프리 HFP 엔드포인트입니다. 출력에서는 HFP 엔드포인트를 기본적으로 숨겨 자동 전환과 단축키 순환이 저음질 채널을 고르지 않게 합니다. 필요하면 장치 탭에서 HFP 출력 표시를 켜세요. 입력의 HFP 엔드포인트는 헤드셋 마이크이므로 항상 선택할 수 있습니다.",
    ],
    &["guide.startup_title", "Startup and tray", "开机启动与托盘", "スタートアップとトレイ", "시작 및 트레이"],
    &[
        "guide.startup_body",
        "When Launch at startup is on, the app starts silently in the tray with the next Windows sign-in. Start minimized to tray controls whether opening the program manually shows the main window or stays in the tray. The tray menu has four items: Output, Input, Open Main Window, Exit.",
        "打开“开机启动”后，下次登录 Windows 时程序会静默进入托盘。“启动时最小化到托盘”决定手动打开程序时是显示主界面还是只留在托盘。托盘右键菜单只有四项：输出、输入、打开主界面、退出。",
        "「スタートアップに登録」をオンにすると、次回の Windows サインイン時にトレイで静かに起動します。「トレイに最小化して起動」は手動起動時にメイン画面を表示するかトレイに留まるかを決めます。トレイメニューは「出力」「入力」「メイン画面を開く」「終了」の 4 項目です。",
        "'시작 시 실행'을 켜면 다음 Windows 로그인 시 트레이에서 조용히 시작됩니다. '트레이로 최소화하여 시작'은 직접 실행할 때 기본 창을 표시할지 트레이에만 머무를지 결정합니다. 트레이 메뉴는 출력, 입력, 기본 창 열기, 종료의 4개 항목입니다.",
    ],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_mapping() {
        assert_eq!(Lang::from_locale("zh-CN"), Lang::ZhCn);
        assert_eq!(Lang::from_locale("zh-TW"), Lang::ZhCn);
        assert_eq!(Lang::from_locale("ja-JP"), Lang::Ja);
        assert_eq!(Lang::from_locale("ko-KR"), Lang::Ko);
        assert_eq!(Lang::from_locale("en-US"), Lang::En);
        assert_eq!(Lang::from_locale("de-DE"), Lang::En);
    }

    #[test]
    fn all_languages_have_every_key() {
        for row in STRINGS {
            for col in 0..5 {
                assert!(!row[col].trim().is_empty(), "empty translation for {} col {}", row[0], col);
            }
        }
        assert_eq!(tr(Lang::ZhCn, "tray.output"), "输出");
        assert_eq!(tr(Lang::Ja, "nav.devices"), "デバイス");
        assert_eq!(tr(Lang::Ko, "nav.hotkeys"), "단축키");
        assert_eq!(tr(Lang::En, "tray.exit"), "Exit");
    }

    #[test]
    fn no_duplicate_keys() {
        let mut keys: Vec<&str> = STRINGS.iter().map(|r| r[0]).collect();
        keys.sort();
        let before = keys.len();
        keys.dedup();
        assert_eq!(before, keys.len());
    }
}
