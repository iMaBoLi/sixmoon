//! The F1 settings menu, drawn in the style of the game's own menus
//! (`ui.rs`: the system's fonts over a purple panel, with alpha). F1 shows
//! and hides it while our window has the focus; Up/Down pick a setting,
//! Left/Right change it, Tab (or PageUp/PageDown) changes the tab, Enter
//! runs the line picked (save, save and restart, preload shaders, reset,
//! close), Esc closes. While it is shown the title sees no keyboard
//! (`crate::SETTINGS_MENU_OPEN`, read by the input module); a pad still works.
//!
//! Its texts come in Portuguese (Brazil), English and Spanish: the IDIOMA /
//! LANGUAGE setting (`SIXMOON_MENU_LANG`; AUTO follows Windows), which the
//! layer also answers the title with (`xpackage`'s user locale), so the game
//! and the menu change together at the next start.
//!
//! The settings are read once at start, so a change is saved at once (as well
//! as by the save lines) to the file `SIXMOON_MENU_FILE` names (the launcher
//! sets it to `sixmoon-settings.txt` and applies it at every start) and takes
//! effect at the next start; "SAVE AND RESTART" starts the launcher again
//! (`SIXMOON_MENU_PLAY`, with `SIXMOON_MENU_ARGS`) and ends this run. The
//! `SIXMOON_MENU_...` settings are the launcher's own choices (DLSS mode, frame
//! generation, frame rate, console, picture size), which it turns into the
//! layer's switches; the others are the switches themselves.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyNameTextW, MAPVK_VK_TO_VSC_EX, MapVirtualKeyW, VK_BACK, VK_DOWN, VK_ESCAPE, VK_F1, VK_F4, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_TAB, VK_UP,
};
use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId};

/// The left mouse button, as a key (`GetAsyncKeyState`).
const VK_LBUTTON: u16 = 0x01;

use super::ui::{Align, Canvas, Face, Overlay, Rgba, Style};
use super::{Host, HostList};

/// The menu's languages, in the order the setting cycles through.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Lang {
    Pt,
    En,
    Es,
}

/// A text in the three languages: Portuguese (Brazil), English, Spanish.
#[derive(Clone, Copy, Debug)]
pub(crate) struct L3(pub &'static str, pub &'static str, pub &'static str);

impl L3 {
    pub(crate) fn get(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::Pt => self.0,
            Lang::En => self.1,
            Lang::Es => self.2,
        }
    }
}

/// The game's language setting (`SIXMOON_MENU_LANG`): the locale name the
/// layer tells the title is the console's, or empty for AUTO (Windows').
pub(crate) const LANG_VAR: &str = "SIXMOON_MENU_LANG";
/// This menu's own language (`SIXMOON_MENU_UI_LANG`): a locale name, or
/// empty for the game's.
pub(crate) const UI_LANG_VAR: &str = "SIXMOON_MENU_UI_LANG";

/// The locale the menu's language stands for, and the language a locale name
/// means ("pt-BR" and the like; anything else is English).
pub(crate) fn lang_of_locale(locale: &str) -> Lang {
    let l = locale.to_ascii_lowercase();
    if l.starts_with("pt") {
        Lang::Pt
    } else if l.starts_with("es") {
        Lang::Es
    } else {
        Lang::En
    }
}

/// Windows' display language of the user ("pt-BR"), for AUTO: the language
/// Windows itself shows in (not the region's formats, which may differ).
pub(crate) fn windows_locale() -> String {
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut name = [0u16; 85];
    // SAFETY: plain queries; room for LOCALE_NAME_MAX_LENGTH characters.
    let n = unsafe { LCIDToLocaleName(u32::from(GetUserDefaultUILanguage()), Some(&mut name), 0) };
    if n <= 1 {
        return "en-US".to_owned();
    }
    String::from_utf16_lossy(&name[..(n - 1) as usize])
}

/// The locale the layer runs with: the setting, or Windows' for AUTO.
pub(crate) fn locale() -> String {
    let set = get(LANG_VAR);
    if set.is_empty() { windows_locale() } else { set }
}

/// What the menu says, per language.
struct Texts {
    title: L3,
    tabs: [L3; 8],
    achievements_locked: [L3; 4],
    save_button: L3,
    help_click: L3,
    about_key: L3,
    about_bind: L3,
    about_head: L3,
    achievement_points: L3,
    achievement_got: L3,
    achievement_not_yet: L3,
    achievement_totals: L3,
    achievements_none: L3,
    achievement_card: L3,
    achievement_platinum: L3,
    press_key: L3,
    key_changed: L3,
    no_bindings: L3,
    keys_need_mnk: L3,
    preset_locked: L3,
    more: L3,
    mouse_buttons: [L3; 5],
    help_pick: L3,
    help_change: L3,
    help_tab: L3,
    help_back: L3,
    live: L3,
    after_restart: L3,
    running_now: L3,
    changed: L3,
    not_set: L3,
    standard: L3,
    /// What the DLSS settings show on a card that is not NVIDIA's.
    dlss_unavailable: L3,
    /// Said when one of them is changed there.
    dlss_nvidia_only: L3,
    framegen_needs_dlss: L3,
    actions: [L3; 8],
    about_actions: [L3; 8],
    /// Said after the first Enter on "close the game".
    confirm_quit: L3,
    confirm_import: L3,
    exported: L3,
    import_queued: L3,
    no_import: L3,
    save_failed: L3,
    rec_title: L3,
    rec_found: L3,
    rec_cpu: L3,
    rec_ram: L3,
    rec_gpu: L3,
    rec_will: L3,
    rec_low_ram: L3,
    rec_apply: L3,
    restart_ask: L3,
    preload_ask: L3,
    preload_again: L3,
    preload_title: L3,
    yes: L3,
    no: L3,
    confirm_preload: L3,
    saved_now: L3,
    saved_next: L3,
    saved_when_exe: L3,
    no_folder: L3,
    not_saved: L3,
    saved_start_yourself: L3,
    restart_failed: L3,
    reset_done: L3,
}

const T: Texts = Texts {
    title: L3("CONFIGURAÇÕES", "SETTINGS", "AJUSTES"),
    tabs: [
        L3("IMAGEM", "PICTURE", "IMAGEN"),
        L3("LUZ", "LIGHT", "LUZ"),
        L3("VELOCIDADE", "SPEED", "VELOCIDAD"),
        L3("CONTROLES", "CONTROLS", "CONTROLES"),
        L3("SISTEMA", "SYSTEM", "SISTEMA"),
        L3("AÇÕES", "ACTIONS", "ACCIONES"),
        L3("CONQUISTAS", "ACHIEVEMENTS", "LOGROS"),
        L3("CHEATS", "CHEATS", "TRUCOS"),
    ],
    achievements_locked: [
        L3("Conquistas desligadas nesta partida: os cheats estão ativados.", "Achievements are off this session: cheats are on.", "Logros desactivados en esta sesión: los trucos están activados."),
        L3("Conquistas desligadas nesta partida: há um mod ligado.", "Achievements are off this session: a mod is on.", "Logros desactivados en esta sesión: hay un mod activado."),
        L3("Conquistas desligadas: este save foi jogado com cheats ou mods.", "Achievements are off: this save was played with cheats or mods.", "Logros desactivados: esta partida se jugó con trucos o mods."),
        L3("Conquistas desligadas: este save não foi feito neste PC (baixado ou copiado).", "Achievements are off: this save was not made on this PC (downloaded or copied).", "Logros desactivados: esta partida no se hizo en este PC (descargada o copiada)."),
    ],
    save_button: L3("SALVAR", "SAVE", "GUARDAR"),
    help_click: L3("CLICAR", "CLICK", "CLIC"),
    about_key: L3("Fixo pela camada: para o jogo, o teclado e o mouse viram um controle de Xbox (o jogo só entende controle). As teclas não trocam de lugar aqui; as do próprio jogo são as de controle, nas opções dele.", "Set by the layer: to the game, the keyboard and the mouse are an Xbox pad (the game only knows pads). The keys cannot be moved here; the game's own are the pad's, in its options.", "Fijo por la capa: para el juego, el teclado y el ratón son un mando de Xbox (el juego solo entiende mandos). Las teclas no se cambian aquí; las del propio juego son las del mando, en sus opciones."),
    about_bind: L3("Enter ou clique para trocar: a próxima tecla (ou botão do mouse) que apertar vira este atalho. Esc cancela. Vale na hora e fica salvo.", "Enter or a click to change it: the next key (or mouse button) pressed becomes this binding. Esc cancels. Applies at once and is saved.", "Enter o clic para cambiarlo: la próxima tecla (o botón del ratón) que pulses será este atajo. Esc cancela. Vale al instante y queda guardado."),
    about_head: L3("Escolha uma linha para ver o que ela faz.", "Pick a line to see what it does.", "Elige una línea para ver qué hace."),
    achievement_points: L3("{n} PONTOS", "{n} POINTS", "{n} PUNTOS"),
    achievement_got: L3("Ganha em {date}.", "Earned on {date}.", "Conseguido el {date}."),
    achievement_not_yet: L3("Ainda não ganha.", "Not earned yet.", "Aún no conseguido."),
    achievement_totals: L3("{got} de {all} ganhas, {points} de {most} pontos. Ficam guardadas neste PC e em Documentos\\sixmoon saves.", "{got} of {all} earned, {points} of {most} points. Kept on this PC and in Documents\\sixmoon saves.", "{got} de {all} conseguidos, {points} de {most} puntos. Se guardan en este PC y en Documentos\\sixmoon saves."),
    achievements_none: L3("Nenhuma conquista ainda: cada uma que o jogo der aparece aqui, com um aviso e um som na hora. Ficam guardadas neste PC e em Documentos\\sixmoon saves.", "No achievements yet: each one the game gives shows here, with a card and a sound at once. They are kept on this PC and in Documents\\sixmoon saves.", "Ningún logro aún: cada uno que dé el juego aparece aquí, con un aviso y un sonido al momento. Se guardan en este PC y en Documentos\\sixmoon saves."),
    achievement_card: L3("CONQUISTA DESBLOQUEADA", "ACHIEVEMENT UNLOCKED", "LOGRO DESBLOQUEADO"),
    achievement_platinum: L3("PLATINA! TODAS AS CONQUISTAS", "PLATINUM! EVERY ACHIEVEMENT", "¡PLATINO! TODOS LOS LOGROS"),
    press_key: L3("APERTE UMA TECLA...", "PRESS A KEY...", "PULSA UNA TECLA..."),
    key_changed: L3("Tecla trocada e salva", "Key changed and saved", "Tecla cambiada y guardada"),
    preset_locked: L3("Travado pelo modo: escolha Modo > Personalizado para mexer", "Locked by the mode: pick Mode > Custom to change it", "Bloqueado por el modo: elige Modo > Personalizado para cambiarlo"),
    keys_need_mnk: L3("Teclas e sensibilidade do mouse: só com Teclado e mouse ligado", "Keys and mouse sensitivity: only with Mouse and keyboard on", "Teclas y sensibilidad del ratón: solo con Teclado y ratón activado"),
    no_bindings: L3("Ligue Teclado e mouse (acima) e reinicie: o arquivo de teclas é criado então", "Turn Mouse and keyboard on (above) and restart: the key file is made then", "Activa Teclado y ratón (arriba) y reinicia: el archivo de teclas se crea entonces"),
    more: L3("MAIS", "MORE", "MÁS"),
    mouse_buttons: [L3("BOTÃO ESQ.", "LEFT BUTTON", "BOTÓN IZQ."), L3("BOTÃO DIR.", "RIGHT BUTTON", "BOTÓN DER."), L3("BOTÃO MEIO", "MIDDLE BUTTON", "BOTÓN CENTRAL"), L3("LATERAL 1", "SIDE 1", "LATERAL 1"), L3("LATERAL 2", "SIDE 2", "LATERAL 2")],
    help_pick: L3("ESCOLHER", "PICK", "ELEGIR"),
    help_change: L3("MUDAR", "CHANGE", "CAMBIAR"),
    help_tab: L3("ABA", "TAB", "PESTAÑA"),
    help_back: L3("VOLTAR", "BACK", "VOLVER"),
    live: L3("AO VIVO", "LIVE", "EN VIVO"),
    after_restart: L3("AO REINICIAR", "AT RESTART", "AL REINICIAR"),
    running_now: L3("Agora, neste jogo aberto: {v}. O que está escolhido acima só vale quando o jogo abrir de novo.", "Now, in this running game: {v}. What is picked above applies only when the game starts again.", "Ahora, en este juego abierto: {v}. Lo elegido arriba solo vale cuando el juego se abra de nuevo."),
    changed: L3("* = mudou: vale na próxima vez que o jogo abrir, salvo se AO VIVO", "* = changed: applies at the next start unless LIVE", "* = cambió: vale al próximo inicio, salvo si EN VIVO"),
    not_set: L3("não definido", "not set", "no definido"),
    standard: L3("padrão", "default", "predeterminado"),
    dlss_unavailable: L3("Indisponível (só NVIDIA RTX)", "Unavailable (NVIDIA RTX only)", "No disponible (solo NVIDIA RTX)"),
    dlss_nvidia_only: L3("O DLSS só funciona em placas NVIDIA RTX. Nesta placa o jogo usa o upscaler dele (FidelityFX).", "DLSS only runs on NVIDIA RTX cards. On this card the game uses its own upscaler (FidelityFX).", "El DLSS solo funciona en tarjetas NVIDIA RTX. En esta tarjeta el juego usa su propio upscaler (FidelityFX)."),
    framegen_needs_dlss: L3("A geração de quadros precisa do DLSS ligado. Ligue o DLSS primeiro.", "Frame generation needs DLSS on. Turn DLSS on first.", "La generación de cuadros necesita el DLSS activado. Activa el DLSS primero."),
    actions: [
        L3("SALVAR", "SAVE", "GUARDAR"),
        L3("PRÉ-TRADUZIR SHADERS (REINICIA O JOGO)", "PRELOAD SHADERS (RESTARTS THE GAME)", "PRETRADUCIR SHADERS (REINICIA EL JUEGO)"),
        L3("CONFIGURAÇÃO RECOMENDADA PARA ESTE PC", "RECOMMENDED SETTINGS FOR THIS PC", "AJUSTES RECOMENDADOS PARA ESTE PC"),
        L3("VOLTAR AOS PADRÕES", "RESET ALL TO PLAY DEFAULTS", "VOLVER A LOS VALORES PREDETERMINADOS"),
        L3("EXPORTAR SAVE", "EXPORT SAVE", "EXPORTAR PARTIDA"),
        L3("IMPORTAR SAVE (VALE NA PRÓXIMA VEZ)", "IMPORT SAVE (AT THE NEXT START)", "IMPORTAR PARTIDA (VALE LA PRÓXIMA VEZ)"),
        L3("FECHAR O JOGO", "QUIT THE GAME", "CERRAR EL JUEGO"),
        L3("FECHAR", "CLOSE", "CERRAR"),
    ],
    about_actions: [
        L3("Grava o que mudou. Se algo só valer depois de reiniciar, pergunta se reinicia agora.", "Saves what changed. If something applies only after a restart, asks whether to restart now.", "Guarda lo que cambió. Si algo solo vale tras reiniciar, pregunta si reinicia ahora."),
        L3("Traduz todos os shaders antes e depois abre o jogo de novo. Demora (até uns 20 minutos) e tira os engasgos da primeira vez. Uma versão nova pode pedir de novo.", "Makes every shader ahead, then starts the game again. Takes a while (up to about 20 minutes) and removes the first run's stutter. A new build may need it again.", "Traduce todos los shaders antes y luego abre el juego de nuevo. Tarda (hasta unos 20 minutos) y quita los tirones de la primera vez. Una versión nueva puede pedirlo otra vez."),
        L3("Lê o processador, a memória e a placa de vídeo e mostra a configuração de melhor desempenho para eles (console, DLSS, geração de quadros).", "Reads the processor, the memory and the graphics card and shows the best-performing settings for them (console, DLSS, frame generation).", "Lee el procesador, la memoria y la tarjeta gráfica y muestra los ajustes de mejor rendimiento para ellos (consola, DLSS, generación de cuadros)."),
        L3("Apaga o arquivo de configuração: os padrões do launcher na próxima vez.", "Removes the settings file: the launcher's defaults at the next start.", "Borra el archivo de ajustes: los valores del launcher la próxima vez."),
        L3("Copia o save do jogo para Documentos\\sixmoon saves (uma pasta com a data e a hora) e abre a pasta. Dá para guardar, mandar para outro PC ou importar depois.", "Copies the game's save to Documents\\sixmoon saves (a folder named with the date and time) and opens it. Keep it, take it to another PC or import it later.", "Copia la partida a Documentos\\sixmoon saves (una carpeta con la fecha y la hora) y la abre. Puedes guardarla, llevarla a otro PC o importarla después."),
        L3("Usa o save mais novo de Documentos\\sixmoon saves (uma exportação ou uma pasta com 'saves' dentro, posta lá). Ele entra na próxima vez que o jogo abrir, antes de carregar; o save de agora é guardado antes, numa pasta 'antes-de-importar'.", "Takes the newest save in Documents\\sixmoon saves (an export, or a folder with 'saves' in it put there). It goes in at the next start, before the game loads; the current save is kept first, in an 'antes-de-importar' folder.", "Usa la partida más nueva de Documentos\\sixmoon saves (una exportación o una carpeta con 'saves' dentro). Entra la próxima vez que se abra el juego, antes de cargar; la partida actual se guarda antes, en una carpeta 'antes-de-importar'."),
        L3("Salva o que mudou aqui no F1 e fecha o jogo, como o X da janela: o jogo é avisado antes de fechar. O progresso é o que o jogo já salvou sozinho.", "Saves what changed here in F1 and quits the game, as the window's close button does: the game is told before it closes. Your progress is what the game saved by itself.", "Guarda lo que cambió aquí en F1 y cierra el juego, como la X de la ventana: el juego recibe el aviso antes de cerrarse. El progreso es lo que el juego ya guardó solo."),
        L3("Fecha este menu. F1 ou Esc também fecham.", "Closes this menu. F1 or Esc close it too.", "Cierra este menú. F1 o Esc también lo cierran."),
    ],
    confirm_quit: L3("Enter de novo: salva e fecha o jogo", "Enter again: save and quit the game", "Enter de nuevo: guarda y cierra el juego"),
    confirm_import: L3("Clique ou Enter DE NOVO para confirmar: importar na próxima vez que o jogo abrir o save", "Click or Enter AGAIN to confirm: import at the next start the save", "Clic o Enter OTRA VEZ para confirmar: importar la próxima vez la partida"),
    exported: L3("Save exportado (a pasta abriu atrás do jogo: Alt+Tab):", "Save exported (the folder opened behind the game: Alt+Tab):", "Partida exportada (la carpeta se abrió detrás del juego: Alt+Tab):"),
    import_queued: L3("Pronto: o save entra quando o jogo abrir de novo (use FECHAR O JOGO e abra de novo)", "Done: the save goes in when the game starts again (use QUIT THE GAME and start it again)", "Listo: la partida entra cuando el juego se abra de nuevo (usa CERRAR EL JUEGO y ábrelo otra vez)"),
    no_import: L3("Nenhum save em Documentos\\sixmoon saves para importar", "No save in Documents\\sixmoon saves to import", "Ninguna partida en Documentos\\sixmoon saves para importar"),
    save_failed: L3("Não deu:", "Could not:", "No se pudo:"),
    rec_title: L3("CONFIGURAÇÃO RECOMENDADA", "RECOMMENDED SETTINGS", "AJUSTES RECOMENDADOS"),
    rec_found: L3("O QUE TEM NESTE PC", "WHAT THIS PC HAS", "LO QUE TIENE ESTE PC"),
    rec_cpu: L3("Processador", "Processor", "Procesador"),
    rec_ram: L3("Memória RAM", "RAM", "Memoria RAM"),
    rec_gpu: L3("Placa de vídeo", "Graphics card", "Tarjeta gráfica"),
    rec_will: L3("O QUE VAI FICAR (MELHOR DESEMPENHO)", "WHAT IT WILL BE (BEST PERFORMANCE)", "LO QUE QUEDARÁ (MEJOR RENDIMIENTO)"),
    rec_low_ram: L3("Atenção: com menos de 32 GB de RAM o jogo usa uns 16 GB só dele (já economizando) e o Windows vai usar o disco: espere engasgos. Deixe o arquivo de paginação do Windows automático, feche o resto e ligue o Resizable BAR na BIOS.", "Note: with less than 32 GB of RAM the game takes about 16 GB alone (already saving) and Windows will use the disk: expect stutter. Leave Windows' page file automatic, close everything else and turn Resizable BAR on in the BIOS.", "Atención: con menos de 32 GB de RAM el juego usa unos 16 GB solo (ya ahorrando) y Windows usará el disco: espera tirones. Deja el archivo de paginación de Windows automático, cierra lo demás y activa Resizable BAR en la BIOS."),
    rec_apply: L3("Aplicar e reiniciar o jogo agora?", "Apply and restart the game now?", "¿Aplicar y reiniciar el juego ahora?"),
    restart_ask: L3("Mudou algo que só vale quando o jogo abrir de novo. Reiniciar agora?", "Something changed that applies only at the next start. Restart now?", "Cambió algo que solo vale al próximo inicio. ¿Reiniciar ahora?"),
    preload_title: L3("PRÉ-TRADUZIR OS SHADERS?", "PRELOAD THE SHADERS?", "¿PRETRADUCIR LOS SHADERS?"),
    preload_ask: L3("Os shaders do jogo ainda não foram traduzidos antes com estas configurações. Vantagem: sem engasgos quando um efeito ou lugar aparece pela primeira vez. Demora uns 15 a 20 minutos: o jogo fecha, traduz tudo e abre de novo sozinho. Respondendo NÃO, não pergunta de novo (dá para fazer depois em F1, AÇÕES).", "The game's shaders were not translated ahead with these settings yet. Benefit: no stutter when an effect or place shows for the first time. Takes about 15 to 20 minutes: the game closes, translates everything and starts again by itself. Answering NO, it does not ask again (it can be done later in F1, ACTIONS).", "Los shaders del juego aún no se tradujeron antes con estos ajustes. Ventaja: sin tirones cuando un efecto o lugar aparece por primera vez. Tarda unos 15 a 20 minutos: el juego se cierra, traduce todo y se abre de nuevo solo. Respondiendo NO, no vuelve a preguntar (se puede hacer después en F1, ACCIONES)."),
    preload_again: L3("Desde a última pré-tradução o jogo mostrou muitas pipelines novas (ele mostra a maioria na primeira vez que carrega o mundo). Pré-traduzir de novo? Agora é bem mais rápido: os shaders já estão prontos, só as pipelines novas são montadas. Depois disso, quase nada engasga. Respondendo NÃO, não pergunta de novo até aparecerem muitas outras.", "Since the last preload the game showed many new pipelines (it shows most of them the first time it loads the world). Preload again? It is much quicker now: the shaders are ready, only the new pipelines are made. After that, hardly anything stutters. Answering NO, it does not ask again until many more show up.", "Desde la última pretraducción el juego mostró muchas pipelines nuevas (muestra la mayoría la primera vez que carga el mundo). ¿Pretraducir de nuevo? Ahora es mucho más rápido: los shaders ya están listos, solo se montan las pipelines nuevas. Después de eso, casi nada da tirones. Respondiendo NO, no vuelve a preguntar hasta que aparezcan muchas más."),
    yes: L3("SIM", "YES", "SÍ"),
    no: L3("NÃO", "NO", "NO"),
    confirm_preload: L3("Enter de novo: salva, fecha o jogo e pré-traduz", "Enter again: save, close the game and preload", "Enter de nuevo: guarda, cierra el juego y pretraduce"),
    saved_now: L3("Salvo. Já está valendo", "Saved. On now", "Guardado. Ya vale"),
    saved_next: L3("Salvo. Vale na próxima vez", "Saved. Applies at the next start", "Guardado. Vale la próxima vez"),
    saved_when_exe: L3("Salvo. Vale quando o sixmoon.exe abrir o jogo", "Saved. Applies when sixmoon.exe starts the game", "Guardado. Vale cuando sixmoon.exe abra el juego"),
    no_folder: L3("Sem pasta para o arquivo de configuração", "No folder for the settings file", "Sin carpeta para el archivo de ajustes"),
    not_saved: L3("Não deu para gravar o arquivo de configuração", "Could not save the settings file", "No se pudo guardar el archivo de ajustes"),
    saved_start_yourself: L3("Salvo. Abra o launcher de novo você mesmo", "Saved. Start the launcher again yourself", "Guardado. Abre el launcher de nuevo tú mismo"),
    restart_failed: L3("Salvo, mas o reinício falhou", "Saved, but the restart failed", "Guardado, pero el reinicio falló"),
    reset_done: L3("Padrões restaurados. Valem na próxima vez", "Reset. Play defaults at the next start", "Valores restaurados. Valen la próxima vez"),
};

/// The tabs, in order; the last one holds the actions.
#[cfg(test)]
const TABS: usize = 8;
const CONTROLS_TAB: usize = 3;
/// The achievements the game sent, kept on this PC (`crate::achieve`): a list to read.
const ACHIEVEMENTS_TAB: usize = 6;
const CHEATS_TAB: usize = 7;
/// The tabs F1 shows: not CONTROLS, whose settings and keys are the launcher's Controls page
/// (2026-12-01: one place for them). Its items stay listed for the launcher (`launcher_json`).
/// Nor SPEED (2): it has no settings left ([`LOCKED_TABS`]).
const F1_TABS: [usize; 6] = [0, 1, 4, 5, ACHIEVEMENTS_TAB, CHEATS_TAB];

/// The tab `step` places from `tab` among [`F1_TABS`].
fn f1_tab_after(tab: usize, step: isize) -> usize {
    let at = F1_TABS.iter().position(|&t| t == tab).unwrap_or(0) as isize;
    F1_TABS[(at + step).rem_euclid(F1_TABS.len() as isize) as usize]
}
const ACTIONS_TAB: usize = 5;
/// The action that preloads shaders.
const PRELOAD: usize = 1;
/// The actions that copy the save out and back in.
const EXPORT: usize = 4;
const IMPORT: usize = 5;
/// The action that quits the game.
const QUIT: usize = 6;
/// The setting that turns MFG Unlocker on.
const MFG: &str = "SIXMOON_MFG_UNLOCKER";
/// The last line of the box: where this build comes from.
const REPO: &str = "sixmoon · srmoon · base: foxhound · GPL-3.0";

/// A setting: the variable, its tab, its name, the values it takes (`""`: not
/// set, the build's own default), whether a change applies at once, and what
/// is said of it while it is picked.
struct Item {
    var: &'static str,
    tab: usize,
    label: L3,
    values: &'static [(&'static str, L3)],
    live: bool,
    about: L3,
}

const ON: L3 = L3("Ligado", "On", "Activado");
const OFF: L3 = L3("Desligado", "Off", "Desactivado");
const ON_UNSET: &[(&str, L3)] = &[("1", ON), ("", OFF)];
const UNSET_ON: &[(&str, L3)] = &[("", OFF), ("1", ON)];
const fn same(s: &'static str) -> L3 {
    L3(s, s, s)
}

/// The first value of each is what the launcher starts with.
#[rustfmt::skip]
const ITEMS: &[Item] = &[
    // ---- Imagem ----
    Item { var: PRESET, tab: 0, label: L3("Modo", "Mode", "Modo"), values: &[("", L3("Personalizado", "Custom", "Personalizado")), ("quality", L3("Qualidade", "Quality", "Calidad")), ("balanced", L3("Equilibrado", "Balanced", "Equilibrado")), ("performance", L3("Desempenho", "Performance", "Rendimiento")), ("max", L3("Desempenho máximo", "Max performance", "Rendimiento máximo")), ("portwatch", L3("Teste do Portwatch", "Portwatch test", "Prueba de Portwatch"))], live: false,
        about: L3("Qualidade dá o máximo de imagem e Desempenho o máximo de fps, em qualquer PC; Equilibrado escolhe pelo seu PC. Desempenho máximo é o Desempenho sem a luz das partículas, por mais fps. Teste do Portwatch é o que o site pede para os testes: Series X, saída 4K com DLSS Qualidade (1440p por dentro), sem geração de quadros e sem a luz das partículas, por mais fps. Os cinco travam Imagem e Luz. O que dá velocidade fica sempre ligado em todos. Personalizado deixa mexer em tudo. Controles e Sistema ficam sempre livres.", "Quality gives the most picture and Performance the most frame rate, on any PC; Balanced picks for your PC. Max performance is Performance without the particle light, for more fps. Portwatch test is what the site asks for its tests: Series X, 4K output with DLSS Quality (1440p inside), no frame generation and no particle light, for more fps. The five lock Picture and Light. Everything for speed is always on in all of them. Custom lets you change everything. Controls and System are always yours.", "Calidad da la mejor imagen y Rendimiento los máximos fps, en cualquier PC; Equilibrado elige según tu PC. Rendimiento máximo es Rendimiento sin la luz de partículas, por más fps. Prueba de Portwatch es lo que el sitio pide para sus pruebas: Series X, salida 4K con DLSS Calidad (1440p por dentro), sin generación de fotogramas y sin la luz de partículas, por más fps. Los cinco bloquean Imagen y Luz. Todo lo que da velocidad queda siempre activado en todos. Personalizado te deja cambiarlo todo. Controles y Sistema siempre quedan libres.") },
    Item { var: "SIXMOON_MENU_DLSS", tab: 0, label: L3("DLSS", "DLSS", "DLSS"), values: &[("quality", L3("Qualidade", "Quality", "Calidad")), ("balanced", L3("Equilibrado", "Balanced", "Equilibrado")), ("performance", L3("Desempenho", "Performance", "Rendimiento")), ("ultraperformance", L3("Ultra desempenho", "Ultra performance", "Ultra rendimiento")), ("dlaa", L3("DLAA (nativo)", "DLAA (native)", "DLAA (nativo)")), ("off", OFF)], live: false,
        about: L3("O upscaler da NVIDIA (só placas RTX) no lugar do do jogo. Qualidade = melhor imagem; Desempenho = mais fps; Ultra desempenho = o mais leve, para placa fraca (imagem mais mole; use com o modelo L); DLAA = sem upscale, mais pesado; Desligado = o upscaler do próprio jogo.", "NVIDIA's upscaler (RTX cards only) in place of the game's. Quality = best picture; Performance = more fps; Ultra performance = the lightest, for a weak card (softer picture; use it with model L); DLAA = no upscale, heavier; Off = the game's own upscaler.", "El upscaler de NVIDIA en lugar del del juego. Calidad = mejor imagen; Rendimiento = más fps; DLAA = sin upscale, más pesado; Desactivado = el del propio juego.") },
    Item { var: "SIXMOON_MENU_FRAMEGEN", tab: 0, label: L3("Geração de quadros", "Frame generation", "Generación de cuadros"), values: &[("0", OFF), ("2", same("2x")), ("3", same("3x")), ("4", same("4x")), ("5", same("5x")), ("6", L3("6x (máximo)", "6x (most)", "6x (máximo)")), ("7", L3("Dinâmico (RTX 50)", "Dynamic (RTX 50)", "Dinámico (RTX 50)"))], live: false,
        about: L3("Quadros que a placa gera entre os renderizados: 2x mostra o dobro, 4x o quádruplo. Mais de 2x só em RTX 50. Dinâmico: a placa escolhe sozinha quantos gerar para chegar na taxa do monitor (só RTX 50; nas outras fica 2x). Aumenta a fluidez, não a resposta dos controles.", "Frames the card makes between the rendered ones: 2x shows twice as many, 4x four times. More than 2x needs an RTX 50. Dynamic: the card picks how many to make to reach the display's refresh rate (RTX 50 only; 2x on others). Smoother, not more responsive.", "Cuadros que la tarjeta genera entre los renderizados: 2x muestra el doble, 4x el cuádruple. Más de 2x solo en RTX 50. Dinámico: la tarjeta elige cuántos generar para llegar a la tasa del monitor (solo RTX 50; en las demás queda 2x). Más fluidez, no más respuesta.") },
    Item { var: MFG, tab: 0, label: L3("MFG Unlocker (RTX 20/30)", "MFG Unlocker (RTX 20/30)", "MFG Unlocker (RTX 20/30)"), values: UNSET_ON, live: false,
        about: L3("Um mod de terceiros: geração de quadros DLSS em RTX 20 e 30. Ligado: baixa do GitHub dele na próxima vez e roda. A NVIDIA não dá suporte; se o jogo falhar, desligue.", "A mod, not ours: DLSS frame generation on RTX 20 and 30 cards. On: downloaded from its GitHub at the next start, then run. NVIDIA does not support it; if the game fails, turn it off.", "Un mod de terceros: generación de cuadros DLSS en RTX 20 y 30. Activado: se descarga de su GitHub la próxima vez y se ejecuta. NVIDIA no lo soporta; si el juego falla, desactívalo.") },
    Item { var: "SIXMOON_MENU_FPS", tab: 0, label: L3("Limite de fps", "Frame rate cap", "Límite de fps"), values: &[("1000", L3("Sem limite", "None", "Sin límite")), ("120", same("120")), ("60", same("60")), ("30", L3("30 (do jogo)", "30 (the game's)", "30 (del juego)"))], live: false,
        about: L3("Trava dos quadros renderizados por segundo. 30 é o ritmo original do jogo no Xbox.", "A cap on the frames rendered a second. 30 is the game's own pace on the Xbox.", "Tope de cuadros renderizados por segundo. 30 es el ritmo original del juego en Xbox.") },
    Item { var: "SIXMOON_MENU_CONSOLE", tab: 0, label: L3("Console", "Console", "Consola"), values: &[("series-x", same("Series X")), ("series-s", L3("Series S (mais rápido)", "Series S (faster)", "Series S (más rápido)"))], live: false,
        about: L3("O perfil de Xbox que o jogo vê. Series X: 1440p, tudo ligado. Series S: 720p interno, mais leve e mais borrado.", "The Xbox profile the game sees. Series X: 1440p, everything on. Series S: 720p inside, lighter and softer.", "El perfil de Xbox que ve el juego. Series X: 1440p, todo activado. Series S: 720p interno, más ligero y borroso.") },
    Item { var: "SIXMOON_MENU_RES", tab: 0, label: L3("Imagem no Series X", "Series X picture", "Imagen en Series X"), values: &[("1440", same("2560x1440")), ("1080to1440", L3("1080p para 1440p", "1080p to 1440p", "1080p a 1440p")), ("4k", same("3840x2160"))], live: false,
        about: L3("Tamanho da imagem. 1080p para 1440p: renderiza em 1080p e o jogo amplia. 3840x2160: a saída 4K original, pesada. Com DLSS ligado, quem decide o tamanho da cena é o modo do DLSS (Desempenho e Ultra desempenho deixam mais leve).", "The picture's size. 1080p to 1440p: rendered at 1080p and upscaled by the game. 3840x2160: the stock 4K output, heavy. With DLSS on, the DLSS mode sets the scene's size (Performance and Ultra performance are lighter).", "Tamaño de la imagen. 1080p a 1440p: se renderiza en 1080p y el juego amplía. 3840x2160: la salida 4K original, pesada. Con DLSS activado, el modo de DLSS decide el tamaño de la escena (Rendimiento y Ultra rendimiento son más ligeros).") },
    Item { var: "SIXMOON_DLSS_PRESET", tab: 0, label: L3("Modelo do DLSS", "DLSS model", "Modelo del DLSS"), values: &[("", L3("Padrão", "Default", "Predeterminado")), ("k", same("K")), ("j", same("J")), ("m", same("M")), ("l", same("L"))], live: false,
        about: L3("O 'cérebro' que o DLSS usa para montar a imagem. Padrão: a NVIDIA escolhe. K: equilibrado, bom em qualquer RTX. M: mais nítido, feito para o DLSS em Desempenho, melhor em RTX 40 e 50. L: o mais forte, feito para o Ultra desempenho, melhor em RTX 50 (pesa um pouco mais). J: parecido com o K, mais macio. Imagem estranha? Volte ao Padrão.", "The 'brain' DLSS builds the picture with. Default: NVIDIA picks. K: balanced, fine on any RTX. M: sharper, made for DLSS on Performance, best on RTX 40 and 50. L: the strongest, made for Ultra performance, best on RTX 50 (a little heavier). J: like K, softer. Odd picture? Go back to Default.", "El 'cerebro' que usa el DLSS para armar la imagen. Predeterminado: NVIDIA elige. K: equilibrado, bueno en cualquier RTX. M: más nítido, hecho para el DLSS en Rendimiento, mejor en RTX 40 y 50. L: el más fuerte, hecho para Ultra rendimiento, mejor en RTX 50 (pesa un poco más). J: parecido al K, más suave. ¿Imagen rara? Vuelve al Predeterminado.") },
    // ---- Luz ----
    Item { var: "SIXMOON_AMBIENT", tab: 1, label: L3("Luz indireta estimada", "Light estimate", "Luz indirecta estimada"), values: &[("0.8", same("0.8")), ("1", same("1")), ("0.5", same("0.5")), ("", OFF)], live: false,
        about: L3("O jogo calcula a luz indireta por ray tracing, que aqui não roda. Isto estima essa luz: maior = ambientes mais claros; desligado = sombras pretas.", "The game traces rays for its indirect light, which does not run here. This estimates that light: higher = brighter rooms; off = black shadows.", "El juego calcula la luz indirecta por ray tracing, que aquí no funciona. Esto la estima: más alto = ambientes más claros; desactivado = sombras negras.") },
    Item { var: "SIXMOON_AMBIENT_SPECULAR", tab: 1, label: L3("Reflexos estimados", "Reflection estimate", "Reflejos estimados"), values: ON_UNSET, live: false,
        about: L3("Estimativa dos reflexos no lugar dos do ray tracing.", "An estimate of the reflections in place of the ray-traced ones.", "Estimación de los reflejos en lugar de los del ray tracing.") },
    Item { var: "SIXMOON_AMBIENT_AIR", tab: 1, label: L3("Limite da neblina", "Fog cap", "Límite de la niebla"), values: &[("0.1", L3("0.1 (mais forte)", "0.1 (strongest)", "0.1 (más fuerte)")), ("0.25", same("0.25")), ("0.5", same("0.5")), ("1", same("1")), ("1.5", same("1.5")), ("2", same("2")), ("", L3("Sem limite (neblina máxima)", "No cap (most fog)", "Sin límite (niebla máxima)"))], live: true,
        about: L3("Sem ray tracing a neblina dos ambientes fica clara demais, um véu branco em lugar escuro. Isto limita quanto o ar espalha de luz: menor = menos neblina. Ao vivo: muda na hora.", "Without ray tracing the air of a room is lit too much, a white veil in dark places. This bounds what the air scatters: lower = less fog. Live: changes at once.", "Sin ray tracing la niebla de los ambientes queda demasiado clara, un velo blanco en lugares oscuros. Esto limita cuánta luz dispersa el aire: menor = menos niebla. En vivo: cambia al instante.") },
    Item { var: "SIXMOON_AMBIENT_AIR_ROOM", tab: 1, label: L3("Neblina dentro de casa", "Indoor fog", "Niebla en interiores"), values: UNSET_ON, live: false,
        about: L3("Ligado: perto de você a neblina não fica mais clara que a parede que você olha, então sala escura com janela clara não fica coberta por um véu branco. Lá fora não muda.", "On: near you the fog is no brighter than the wall you look at, so a dark room with a bright window is not covered by a white veil. Outdoors does not change.", "Activado: cerca de ti la niebla no queda más clara que la pared que miras, así una sala oscura con ventana clara no queda cubierta por un velo blanco. Afuera no cambia.") },
    Item { var: "SIXMOON_AMBIENT_ALPHA", tab: 1, label: L3("Luz das partículas dentro de casa", "Particle light indoors", "Luz de partículas en interiores"), values: UNSET_ON, live: false,
        about: L3("Ligado: poeira, fumaça e partículas dentro de casa não ficam mais claras que a luz em volta. Pesa: uns 25% de fps a menos.", "On: dust, smoke and particles indoors are no brighter than the light around them. Heavy: about 25% fewer fps.", "Activado: polvo, humo y partículas en interiores no quedan más claros que la luz alrededor. Pesa: unos 25% menos de fps.") },
    Item { var: "SIXMOON_DXR", tab: 1, label: L3("Ray tracing (RTX)", "Ray tracing (RTX)", "Ray tracing (RTX)"), values: UNSET_ON, live: false,
        about: L3("Os raios do jogo rodam nos núcleos de ray tracing da placa RTX: sombras distantes com folhas, reflexos de verdade na água e no chão e a luz que rebate nas coisas. Em teste e desligado em todos os modos: pesa no processador e pode picotar o som.", "The game's rays run on the RTX card's ray-tracing cores: far shadows through the leaves, real reflections on water and floors and the light that bounces off things. Being tested, and off in every mode: it weighs on the processor and can break up the sound.", "Los rayos del juego corren en los núcleos de ray tracing de la tarjeta RTX: sombras lejanas con hojas, reflejos reales en el agua y el suelo y la luz que rebota en las cosas. En prueba y desactivado en todos los modos: pesa en el procesador y puede entrecortar el sonido.") },
    Item { var: "SIXMOON_WATER_LIGHT", tab: 1, label: L3("Luz da água", "Water light", "Luz del agua"), values: &[("", ON), ("0", OFF)], live: false,
        about: L3("Dois programas de luz da água. Desligado: água mais escura e azul, sem blocos pretos, e uns 15 ms a menos na placa.", "Two of the game's water light programs. Off: darker, bluer water without black blocks, and about 15 ms less on the card.", "Dos programas de luz del agua. Desactivado: agua más oscura y azul, sin bloques negros, y unos 15 ms menos en la tarjeta.") },
    Item { var: "SIXMOON_LEAVE_OUT", tab: 1, label: L3("Calor e decal defrag", "Heat haze and decal defrag", "Calor y decal defrag"), values: &[("02384a60fda6f2d0,731a39171b568298", L3("Deixados de fora", "Left out", "Omitidos")), ("", L3("Rodam (lento, borra)", "Run (slower, smears)", "Se ejecutan (lento, borra)"))], live: false,
        about: L3("Dois passos que borram blocos da imagem, também na água. Deixados de fora = imagem limpa e mais fps.", "Two passes that smear blocks of the picture, on water too. Left out = a clean picture and more fps.", "Dos pasos que emborronan bloques de la imagen, también en el agua. Omitidos = imagen limpia y más fps.") },
    Item { var: "SIXMOON_EARLY_DEPTH", tab: 1, label: L3("Teste de profundidade cedo", "Early depth test", "Test de profundidad temprano"), values: ON_UNSET, live: false,
        about: L3("Os pixel shaders testam a profundidade antes, como no console. Ligado = mais fps; só desligue para testar.", "Pixel programs keep the console's early depth test. On = more fps; turn it off only to test.", "Los pixel shaders prueban la profundidad antes, como en la consola. Activado = más fps; desactívalo solo para probar.") },
    // ---- Sistema ----
    Item { var: LANG_VAR, tab: 4, label: L3("Idioma do jogo", "Game language", "Idioma del juego"), values: &[("", L3("Auto (o do Windows)", "Auto (Windows')", "Auto (el de Windows)")), ("pt-BR", same("Português (Brasil)")), ("en-US", same("English")), ("es-ES", same("Español (España)")), ("es-MX", same("Español (México)")), ("fr-FR", same("Français")), ("de-DE", same("Deutsch")), ("it-IT", same("Italiano")), ("pl-PL", same("Polski")), ("ru-RU", same("Русский")), ("ja-JP", same("日本語")), ("ko-KR", same("한국어")), ("zh-Hans", same("中文 (简体)")), ("zh-Hant", same("中文 (繁體)"))], live: false,
        about: L3("O idioma que a camada informa ao jogo como idioma do console (os 13 que o jogo aceita). Vale quando o jogo abrir de novo.", "The language the layer tells the game is the console's (the 13 the game accepts). Applies at the next start.", "El idioma que la capa informa al juego como idioma de la consola (los 13 que acepta el juego). Vale al próximo inicio.") },
    Item { var: UI_LANG_VAR, tab: 4, label: L3("Idioma deste menu", "This menu's language", "Idioma de este menú"), values: &[("", L3("Igual ao do jogo", "Same as the game's", "Igual que el juego")), ("pt-BR", same("Português")), ("en-US", same("English")), ("es-ES", same("Español"))], live: true,
        about: L3("O idioma deste menu (F1), ao vivo.", "This menu's (F1) language, at once.", "El idioma de este menú (F1), al instante.") },
    Item { var: "SIXMOON_FPS_LINE", tab: 4, label: L3("FPS no canto da tela", "FPS at the top", "FPS en la esquina"), values: &[("0", OFF), ("1", ON)], live: true,
        about: L3("A linha FPS no canto superior esquerdo. Ao vivo: muda na hora.", "The FPS line in the top left corner. Live: changes at once.", "La línea FPS en la esquina superior izquierda. En vivo: cambia al instante.") },
    Item { var: "SIXMOON_NOTICE", tab: 4, label: L3("Aviso no início", "Start notice", "Aviso al inicio"), values: &[("", ON), ("0", OFF)], live: false,
        about: L3("O texto sobre a placa e a geração de quadros nos primeiros 30 segundos.", "The text about the card and frame generation in the first 30 seconds.", "El texto sobre la tarjeta y la generación de cuadros en los primeros 30 segundos.") },
    Item { var: "SIXMOON_SKIP_BINK", tab: 4, label: L3("Pular vídeos de abertura", "Skip startup videos", "Saltar vídeos de inicio"), values: &[("0", OFF), ("1", ON)], live: true,
        about: L3("Ligado: os vídeos que não repetem (logos e abertura) acabam na hora. Pode pular também outros vídeos do jogo que não repetem. Ao vivo: vale a partir do próximo vídeo.", "On: videos that do not loop (logos and the intro) end at once. It may skip other videos of the game that do not loop too. Live: applies from the next video on.", "Activado: los vídeos que no se repiten (logos e intro) terminan al instante. Puede saltar también otros vídeos del juego que no se repiten. En vivo: vale desde el próximo vídeo.") },
    Item { var: "SIXMOON_DISCORD", tab: 4, label: L3("Status no Discord", "Discord status", "Estado en Discord"), values: &[("", ON), ("0", OFF)], live: false,
        about: L3("Com o Discord aberto, seu perfil mostra que você está jogando sixmoon, há quanto tempo e um botão para o servidor. Não usa sua conta nem pesa no jogo.", "With Discord open, your profile shows you are playing sixmoon, for how long, and a button to the server. It does not use your account or slow the game.", "Con Discord abierto, tu perfil muestra que juegas a sixmoon, desde cuándo y un botón al servidor. No usa tu cuenta ni pesa en el juego.") },
    Item { var: "SIXMOON_PANEL", tab: 4, label: L3("Painel de números (F3)", "Stats panel (F3)", "Panel de números (F3)"), values: &[("0", OFF), ("1", ON)], live: true,
        about: L3("Números da camada (fps, cópias, memória) no canto da tela. F3 também liga e desliga. Custa um pouco de fps.", "The layer's numbers (fps, copies, memory) in the corner. F3 shows and hides it too. Costs a little fps.", "Números de la capa (fps, copias, memoria) en la esquina. F3 también lo muestra y oculta. Cuesta un poco de fps.") },
    Item { var: "SIXMOON_FULLSCREEN", tab: 4, label: L3("Tela cheia (sem borda)", "Fullscreen (no border)", "Pantalla completa (sin borde)"), values: UNSET_ON, live: false,
        about: L3("Janela sem borda do tamanho do monitor.", "A borderless window the size of the monitor.", "Ventana sin borde del tamaño del monitor.") },
    Item { var: "SIXMOON_MNK", tab: CONTROLS_TAB, label: L3("Teclado e mouse", "Mouse and keyboard", "Teclado y ratón"), values: UNSET_ON, live: false,
        about: L3("Ligado: joga com teclado e mouse, e o jogo mostra as teclas na tela. As teclas e a sensibilidade ficam em bindings.ini, na pasta %LOCALAPPDATA%\\sixmoon. Desligado: só controle.", "On: play with a keyboard and mouse, and the game shows key prompts. The keys and sensitivity are in bindings.ini, in %LOCALAPPDATA%\\sixmoon. Off: controllers only.", "Activado: juega con teclado y ratón, y el juego muestra las teclas. Las teclas y la sensibilidad están en bindings.ini, en %LOCALAPPDATA%\\sixmoon. Desactivado: solo mando.") },
    Item { var: "SIXMOON_MOUSE_SENS", tab: CONTROLS_TAB, label: L3("Sensibilidade do mouse", "Mouse sensitivity", "Sensibilidad del ratón"), values: &[("0.0005", same("1")), ("0.00075", same("2")), ("0.001", same("3")), ("0.00125", same("4")), ("", L3("5 (padrão)", "5 (default)", "5 (predeterminado)")), ("0.00175", same("6")), ("0.002", same("7")), ("0.0025", same("8")), ("0.003", same("9")), ("0.004", same("10"))], live: true,
        about: L3("Quanto a câmera gira com o mouse (mouse 1 para 1). Ao vivo: muda na hora. As teclas [ e ] também ajustam jogando.", "How far the camera turns with the mouse (1:1 mouse). Live: changes at once. The [ and ] keys adjust it while playing too.", "Cuánto gira la cámara con el ratón (ratón 1:1). En vivo: cambia al instante. Las teclas [ y ] también lo ajustan jugando.") },
    Item { var: "SIXMOON_CONTROLS", tab: CONTROLS_TAB, label: L3("Ícones de controle", "Control prompts", "Iconos de control"), values: &[("", same("Auto")), ("keyboard", L3("Teclado", "Keyboard", "Teclado")), ("gamepad", L3("Controle", "Gamepad", "Mando")), ("dualsense", L3("DualSense (nativo)", "DualSense (native)", "DualSense (nativo)"))], live: false,
        about: L3("Auto: ícones de controle, ou de teclado com Teclado e mouse ligado. Controle ou DualSense: só controle. Teclado: o jogo sempre vê teclado e mouse.", "Auto: controller prompts, keyboard ones with mouse and keyboard on. Gamepad, DualSense: controllers only. Keyboard: the game always sees the keyboard and mouse.", "Auto: iconos de mando, o de teclado con teclado y ratón activado. Mando o DualSense: solo mando. Teclado: el juego siempre ve teclado y ratón.") },
    Item { var: "SIXMOON_VEHICLE_AUTO_CENTER", tab: CONTROLS_TAB, label: L3("Câmera volta atrás do veículo", "Vehicle auto-center", "Cámara vuelve tras el vehículo"), values: UNSET_ON, live: true,
        about: L3("Ligado: o jogo traz a câmera de volta para trás do veículo que você dirige. Desligado: a câmera fica onde você virou. Ao vivo.", "On: the game swings the camera back behind a vehicle you drive. Off: the camera stays where you turned it. Live.", "Activado: el juego vuelve la cámara detrás del vehículo que conduces. Desactivado: la cámara queda donde la giraste. En vivo.") },
    Item { var: "SIXMOON_MOUSE_INVERT_Y", tab: CONTROLS_TAB, label: L3("Inverter o mouse (cima e baixo)", "Invert the mouse (up and down)", "Invertir el ratón (arriba y abajo)"), values: UNSET_ON, live: false,
        about: L3("Mover o mouse para cima olha para baixo, como em alguns jogos de avião.", "Moving the mouse up looks down, as in some flying games.", "Mover el ratón hacia arriba mira hacia abajo, como en algunos juegos de aviones.") },
    Item { var: "SIXMOON_MOUSE_CAPTURE", tab: CONTROLS_TAB, label: L3("Prender o mouse", "Mouse capture", "Capturar el ratón"), values: UNSET_ON, live: false,
        about: L3("O mouse fica preso e escondido na janela do jogo (Mouse na câmera já faz isso).", "The mouse stays hidden inside the game's window (mouse look does this by itself).", "El ratón queda oculto dentro de la ventana del juego (el ratón en la cámara ya lo hace).") },
    Item { var: "SIXMOON_ADVISOR", tab: 4, label: L3("O que limita o fps (F2)", "What limits fps (F2)", "Qué limita los fps (F2)"), values: &[("0", OFF), ("1", ON)], live: true,
        about: L3("Uma linha no alto diz o que segura o fps (a placa, o processador, shaders ainda sendo feitos) e o que pode ajudar. F2 liga e desliga jogando.", "A line at the top says what holds the frame rate back (the card, the CPU, shaders still being made) and what may help. F2 turns it on or off while you play.", "Una línea arriba dice qué frena los fps (la tarjeta, el procesador, shaders aún en preparación) y qué puede ayudar. F2 lo activa o desactiva jugando.") },
    Item { var: "SIXMOON_MOVIE_GATE", tab: 0, label: L3("Geração pausa nos vídeos", "Frame gen paused in movies", "Generación pausada en vídeos"), values: UNSET_ON, live: false,
        about: L3("Ligado: a geração de quadros pausa enquanto o jogo passa um vídeo. No mundo o jogo mexe com vídeo quase todo quadro, então ligado pode deixar a geração desligada o tempo todo.", "On: frame generation pauses while the game plays a movie. In the world the game works on a movie nearly every frame, so on may leave frame generation off the whole time.", "Activado: la generación de cuadros se pausa mientras el juego reproduce un vídeo. En el mundo el juego usa vídeo casi cada cuadro, así que activado puede dejarla apagada todo el tiempo.") },
    Item { var: "SIXMOON_SHADOW_LIFT", tab: 1, label: L3("Clarear sombras cinzas", "Gray shadow lift", "Aclarar sombras grises"), values: &[("0", L3("0% (desligado)", "0% (off)", "0% (desactivado)")), ("0.03", same("10%")), ("0.06", same("20%")), ("0.09", same("30%")), ("0.12", same("40%")), ("0.15", same("50%")), ("0.18", same("60%")), ("0.21", same("70%")), ("0.24", same("80%")), ("0.27", same("90%")), ("0.3", L3("100% (máximo)", "100% (most)", "100% (máximo)"))], live: true,
        about: L3("Clareia as sombras que ficam cinzas e escuras demais. Ao vivo: muda na hora.", "Lifts shadows that come out too gray and dark. Live: changes at once.", "Aclara las sombras que quedan demasiado grises y oscuras. En vivo: cambia al instante.") },
    Item { var: "SIXMOON_PROBE_NEUTRAL", tab: 1, label: L3("Luz estimada neutra", "Neutral probe light", "Luz estimada neutra"), values: &[("0.3", ON), ("0", OFF)], live: false,
        about: L3("Ligado: luz cinza simples onde a estimativa de luz não tem nada, no lugar de uma cor estranha. Sem efeito com ray tracing ligado ou estimativa de luz desligada.", "On: plain gray light where the light estimate has none, in place of a coloured cast. No effect with ray tracing on or the light estimate off.", "Activado: luz gris simple donde la estimación de luz no tiene nada, en lugar de un tono extraño. Sin efecto con ray tracing activado o estimación de luz desactivada.") },
    Item { var: "SIXMOON_IME_ENGLISH", tab: 4, label: L3("Teclado em inglês", "English keyboard", "Teclado en inglés"), values: UNSET_ON, live: false,
        about: L3("Força o layout de teclado em inglês dentro do jogo.", "Forces the English keyboard layout inside the game.", "Fuerza la disposición de teclado en inglés dentro del juego.") },
    // `crate::memguard`'s commit floor: off only for a PC whose commit is nearly all taken
    // before the game starts (a player's 5 runs of 1 December 2026: 0.4 to 3.3 GB free of
    // 48 GB, pipelines put off for good, a black screen at 1 frame a second).
    Item { var: "SIXMOON_COMMIT_FLOOR_MB", tab: 4, label: L3("Trava de memória", "Memory guard", "Seguro de memoria"), values: &[("", L3("Ligada", "On", "Activado")), ("0", L3("Desligada", "Off", "Desactivado"))], live: false,
        about: L3("Ligada (padrão): o sixmoon espera o Windows ter memória livre antes de criar os gráficos, para o jogo não fechar sem memória. Desligue só se o jogo ficar em tela preta a 1 fps logo no começo: aí o Windows está sem memória reservada livre (feche programas pesados). Desligada, o jogo segue, mas pode fechar sozinho se a memória acabar.", "On (default): sixmoon waits for Windows to have free memory before making the graphics, so the game does not close for lack of it. Turn it off only if the game stays on a black screen at 1 fps right at the start: Windows is then short of free committed memory (close heavy programs). Off, the game goes on, but it may close by itself if memory runs out.", "Activado (por defecto): sixmoon espera a que Windows tenga memoria libre antes de crear los gráficos, para que el juego no se cierre sin memoria. Desactívelo solo si el juego queda en pantalla negra a 1 fps al empezar: Windows no tiene memoria reservada libre (cierre programas pesados). Desactivado, el juego sigue, pero puede cerrarse solo si la memoria se acaba.") },
];

/// What the PC has, for the recommended settings.
#[derive(Clone, Debug, Default)]
struct Pc {
    cpu: String,
    threads: usize,
    ram_mb: u64,
    gpu: String,
    vram_mb: u64,
}

impl Pc {
    fn read() -> Pc {
        let (gpu, vram) = sixmoon_shader::emit::host::hardware_adapter().map(|(_, name, vram)| (name, vram)).unwrap_or_default();
        Pc {
            cpu: cpu_name().unwrap_or_default(),
            threads: std::thread::available_parallelism().map_or(0, |n| n.get()),
            ram_mb: crate::residency::total_ram().unwrap_or(0) >> 20,
            gpu: gpu.trim().to_owned(),
            vram_mb: vram >> 20,
        }
    }
}

/// The processor's name, as Windows keeps it.
pub(super) fn cpu_name() -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, value) = (wide("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"), wide("ProcessorNameString"));
    let mut buffer = [0u16; 128];
    let mut bytes = (buffer.len() * 2) as u32;
    // SAFETY: room for `bytes` bytes.
    let error = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buffer.as_mut_ptr().cast(), &mut bytes)
    };
    if error != 0 {
        return None;
    }
    let n = (bytes as usize / 2).saturating_sub(1).min(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..n]).trim().to_owned())
}

/// The model number of an RTX card's name (5090, 4070, ...).
fn rtx_model(gpu: &str) -> Option<u32> {
    let upper = gpu.to_ascii_uppercase();
    let at = upper.find("RTX")?;
    let digits: String = upper[at + 3..].trim_start().chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|m: &u32| (2000..10000).contains(m))
}

/// The settings that play best on `pc`: the variable and its value, in the
/// menu's order. The layer's time is the CPU's (the card idles), so the
/// picture's settings follow the card's memory and class, and memory comes
/// first: with less RAM the lean copies and the smaller console.
fn recommend(pc: &Pc) -> Vec<(&'static str, &'static str)> {
    let model = rtx_model(&pc.gpu);
    let class = model.map_or(0, |m| m % 100);
    let series = model.map_or(0, |m| m / 100);
    // Series X (the full textures) from 32 GB of RAM and a 12 GB card on: with "save memory",
    // which these PCs get below 48 GB, it takes 16-17 GB of RAM. Windows shows a 32 GB PC as a
    // little under 32 GB, and a 12 GB card as a little under 12 GB. Series S below that: its
    // textures are smaller (a player with 32 GB and an RTX 4070 Ti found them worse).
    let big = pc.vram_mb >= 11 * 1024 && pc.ram_mb >= 28 * 1024;
    let dlss = match (model, class) {
        (None, _) => "off",
        (Some(_), c) if c >= 80 && pc.vram_mb >= 14 * 1024 => "quality",
        // Ampere's 60-class cards with 8 GB can use Balanced at 1080p without
        // dropping to the noticeably softer Performance input resolution.
        // Keep the Series S texture profile on these cards: the 8 GB VRAM
        // budget, not shader throughput, is still the limiting constraint.
        (Some(m), 60) if (3000..4000).contains(&m) && pc.vram_mb >= 8 * 1024 => "balanced",
        (Some(_), c) if c >= 70 => "balanced",
        _ => "performance",
    };
    let framegen = match series {
        50 => "4",
        40 => "2",
        _ => "0",
    };
    vec![
        ("SIXMOON_MENU_CONSOLE", if big { "series-x" } else { "series-s" }),
        ("SIXMOON_MENU_RES", "1440"),
        ("SIXMOON_MENU_DLSS", dlss),
        ("SIXMOON_MENU_FRAMEGEN", framegen),
        ("SIXMOON_MFG_UNLOCKER", ""),
        // 60 rendered at most: the game renders 25 to 33 in its world, so this only stops the
        // title screen and menus running at hundreds a second for nothing.
        ("SIXMOON_MENU_FPS", "60"),
        ("SIXMOON_MNK", "1"),
        ("SIXMOON_FULLSCREEN", "1"),
    ]
}

/// The setting that picks a mode ([`presets`]): `""` custom, else the mode's name.
const PRESET: &str = "SIXMOON_PRESET";
/// The tabs a mode locks: the picture and the light (the controls and the system stay the
/// player's: keys, language, full screen and panels change no frame rate). The speed tab is
/// gone (the player's choice, 3 December 2026): everything for speed is always on, in every
/// mode, and saving memory follows the PC by itself (`apps/sixmoon/src/play.rs`); the modes
/// change only the picture.
const LOCKED_TABS: [usize; 2] = [0, 1];

/// Light settings a mode does not lock: the fog and particle light brought from Darner
/// (1.3.0). Under the lock the player could not try them at all in a mode (5 December 2026), and
/// no mode has a value for them; picking a mode puts them back to the default (`apply_mode`).
const FREE_IN_MODES: [&str; 3] = ["SIXMOON_AMBIENT_AIR", "SIXMOON_AMBIENT_AIR_ROOM", "SIXMOON_AMBIENT_ALPHA"];

/// Whether a mode holds `item` at its own value or the default ([`LOCKED_TABS`]).
fn locked_by_mode(item: &Item) -> bool {
    item.var != PRESET && LOCKED_TABS.contains(&item.tab) && !FREE_IN_MODES.contains(&item.var)
}

/// The modes' settings (`SIXMOON_PRESET`): Balanced is the recommended ones for `pc`
/// ([`recommend`]); Quality and Performance are the two ends sixmoon has, whatever the PC
/// (the player's choice, 2026-11-30): Quality the 3840x2160 output with DLAA, the Series X
/// profile; Performance the Series S profile at 540 lines and frame generation (4x on an RTX 50, 2x on the others). Frame generation
/// follows the card in all three: a factor it cannot make is refused. The ray tracing on the
/// card is off in all three (the player's choice, 3 December 2026: with it on, the processor is
/// so busy that the sound broke up where many voices play; the menu's row still turns it on).
/// Portwatch test is the site's test settings: Series X, 4K out of 1440 lines, no frame generation.
fn presets(pc: &Pc) -> [(&'static str, Vec<(&'static str, &'static str)>); 5] {
    const KEYS: [&str; 4] = ["SIXMOON_MENU_CONSOLE", "SIXMOON_MENU_RES", "SIXMOON_MENU_DLSS", "SIXMOON_MENU_FRAMEGEN"];
    let rec = recommend(pc);
    let get = |key: &str| -> &'static str { rec.iter().find(|(k, _)| *k == key).map_or("", |(_, v)| *v) };
    // 4x on an RTX 50, not its 6x: from the frozen save, 6x rendered 23.2 fps in the middle and
    // 4x 28.0 (making five frames for each costs the card); 2x on the others.
    let most_frames = if rtx_model(&pc.gpu).is_some_and(|m| m / 100 == 50) { "4" } else { "2" };
    // (console, picture, DLSS, frame generation)
    let mode = |set: [&'static str; 4], rays: &'static str| -> Vec<(&'static str, &'static str)> {
        let mut values: Vec<(&'static str, &'static str)> = KEYS
            .iter()
            .map(|&key| {
                let value = match key {
                    "SIXMOON_MENU_CONSOLE" => set[0],
                    "SIXMOON_MENU_RES" => set[1],
                    "SIXMOON_MENU_DLSS" => set[2],
                    "SIXMOON_MENU_FRAMEGEN" => set[3],
                    _ => get(key),
                };
                (key, value)
            })
            .collect();
        values.push(("SIXMOON_DXR", rays));
        values
    };
    let framegen = get("SIXMOON_MENU_FRAMEGEN");
    [
        ("quality", mode(["series-x", "4k", "dlaa", framegen], "")),
        (
            "balanced",
            mode([get("SIXMOON_MENU_CONSOLE"), get("SIXMOON_MENU_RES"), get("SIXMOON_MENU_DLSS"), framegen], ""),
        ),
        // (DLSS Performance: the Series S scene at 540 lines, 23.3-28.0-30.0 fps; at 720 it was
        // 24.9 in the middle, and Ultra performance's 360 lines made the character flicker, as
        // the title's people do in scenes drawn that small.)
        ("performance", mode(["series-s", "1440", "performance", most_frames], "")),
        // Performance without the particle light indoors (the player's choice, 6 December 2026):
        // that light costs about a quarter of the frame rate (25 to 17.3 fps on the fixed bench).
        ("max", {
            let mut values = mode(["series-s", "1440", "performance", most_frames], "");
            values.push(("SIXMOON_AMBIENT_ALPHA", ""));
            values
        }),
        // What the Portwatch site asks for its tests (the player's choice, 3 December 2026):
        // the scene at 2560x1440 and a 3840x2160 output (DLSS Quality), no frame generation.
        // 22.5 fps in the middle on the street save, 14.5 at the 1 % low. Particle light indoors
        // off (unset), for the frame rate (the player's choice, 6 December 2026): about a quarter.
        ("portwatch", {
            let mut values = mode(["series-x", "4k", "quality", "0"], "");
            values.push(("SIXMOON_AMBIENT_ALPHA", ""));
            values
        }),
    ]
}

/// The mode `values` holds (`SIXMOON_PRESET`), when it is one that locks.
/// What a mode leaves the settings of the tabs it locks that it does not set itself: the
/// build's own default. Shown as "default"; a save takes its line out of the settings file
/// (an empty value there would unset the switch, not give its default).
const DEFAULT_MARK: &str = "\u{1}default";

fn mode_of(values: &[String]) -> Option<&str> {
    let at = ITEMS.iter().position(|i| i.var == PRESET)?;
    let mode = values.get(at)?.as_str();
    (!mode.is_empty()).then_some(mode)
}

/// The size of the file of the pipelines the title has created
/// (`known-pipelines.bin` in the pipeline library's folder): 0 if none.
fn known_pipelines_bytes() -> u64 {
    crate::pipeline::library_folder()
        .and_then(|d| std::fs::metadata(d.join("known-pipelines.bin")).ok())
        .map_or(0, |m| m.len())
}

/// The file that says the recommended settings were offered on this PC.
fn recommended_mark() -> Option<std::path::PathBuf> {
    let home = match std::env::var_os("SIXMOON_HOME") {
        Some(home) => std::path::PathBuf::from(home),
        None => std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("sixmoon"),
    };
    Some(home.join("recommended"))
}

/// The menu's language, for the layer's other pictures (the F3 panel).
pub(super) fn ui_lang() -> Lang {
    lang()
}

/// The language the menu shows in now: its own setting, else the game's.
fn lang() -> Lang {
    let own = get(UI_LANG_VAR);
    lang_of_locale(&if own.trim().is_empty() { locale() } else { own })
}

fn get(var: &str) -> String {
    std::env::var(var).unwrap_or_default()
}

/// Where the menu saves: the file `SIXMOON_MENU_FILE` names (`sixmoon play` sets it); else,
/// however the game was started (a script, another launcher), the one `sixmoon play` reads at
/// every start, `sixmoon-settings.txt` in `SIXMOON_HOME` or `%LOCALAPPDATA%\sixmoon`.
fn settings_file() -> Option<std::path::PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    set("SIXMOON_MENU_FILE")
        .or_else(|| set("SIXMOON_HOME").map(|home| home.join("sixmoon-settings.txt")))
        .or_else(|| set("LOCALAPPDATA").map(|base| base.join("sixmoon").join("sixmoon-settings.txt")))
}

pub(crate) fn warmup_seconds() -> Option<u64> {
    get("SIXMOON_WARMUP_RESTART").parse().ok().filter(|s| *s > 0)
}

/// How long the start's notice shows.
const NOTICE_FOR: Duration = Duration::from_secs(20);

/// The start's notice ([`Menu::draw`]): the card and what it does for frame
/// generation (`crate::streamline::notice`, in the menu's language), and, on
/// the warm-up start, that the game restarts by itself. `SIXMOON_NOTICE=0`:
/// none.
fn start_notice() -> Vec<String> {
    if get("SIXMOON_NOTICE") == "0" {
        return Vec::new();
    }
    let lang = lang();
    let mut lines = Vec::new();
    if let Some(seconds) = warmup_seconds() {
        lines.push(L3(
            "Primeira vez desta versão: {s} segundos depois de entrar no jogo, ele reinicia sozinho uma vez (um aquecimento que tira os engasgos).",
            "First start of this version: {s} seconds after you get into the game, it restarts by itself once (a warm-up that removes the stutter).",
            "Primera vez de esta versión: {s} segundos después de entrar al juego, se reinicia solo una vez (un calentamiento que quita los tirones).",
        ).get(lang).replace("{s}", &seconds.to_string()));
    }
    if !nvidia_card() {
        lines.push(T.dlss_nvidia_only.get(lang).to_owned());
    }
    let rtx50 = crate::streamline::adapter_name().is_some_and(|n| n.to_ascii_uppercase().contains("RTX 50"));
    for line in crate::streamline::notice() {
        if rtx50 && line == "MORE THAN 2X NEEDS AN RTX 50 CARD" {
            continue;
        }
        lines.push(notice_line(&line, lang));
    }
    lines
}

/// One of `crate::streamline::notice`'s lines in the menu's language.
fn notice_line(line: &str, lang: Lang) -> String {
    if let Some(name) = line.strip_prefix("GPU: ") {
        // (The card's own name as Windows writes it, not the dots' capitals.)
        let name = crate::streamline::adapter_name().map_or_else(|| name.to_owned(), |n| n.trim().to_owned());
        return format!("{}: {name}", L3("Placa de vídeo", "Graphics card", "Tarjeta gráfica").get(lang));
    }
    const LINES: &[(&str, L3)] = &[
        ("FRAME GEN: DLSS, SUPPORTED HERE (F1 MENU: 2X-6X)", L3("Geração de quadros: DLSS, funciona nesta placa (F1, IMAGEM: 2x a 6x)", "Frame generation: DLSS, supported here (F1, PICTURE: 2x to 6x)", "Generación de cuadros: DLSS, funciona en esta tarjeta (F1, IMAGEN: 2x a 6x)")),
        ("MORE THAN 2X NEEDS AN RTX 50 CARD", L3("Mais de 2x precisa de uma RTX 50", "More than 2x needs an RTX 50", "Más de 2x necesita una RTX 50")),
        ("DLSS FRAME GEN: NVIDIA DLSS FILES NOT FOUND", L3("Geração de quadros DLSS: os arquivos da NVIDIA não foram encontrados", "DLSS frame generation: NVIDIA's files were not found", "Generación de cuadros DLSS: no se encontraron los archivos de NVIDIA")),
        ("DLSS FRAME GEN: NOT ON THIS CARD (RTX 40 AND UP)", L3("Geração de quadros DLSS: não funciona nesta placa (precisa de RTX 40 ou mais nova)", "DLSS frame generation: not on this card (RTX 40 and newer)", "Generación de cuadros DLSS: no funciona en esta tarjeta (RTX 40 o más nueva)")),
        ("FRAME GEN: DLSS, UNLOCKED BY A MOD (F1 MENU: 2X-6X)", L3("Geração de quadros: DLSS, liberada por um mod (F1: 2x a 6x)", "Frame generation: DLSS, unlocked by a mod (F1: 2x to 6x)", "Generación de cuadros: DLSS, desbloqueada por un mod (F1: 2x a 6x)")),
        ("NVIDIA DOES NOT SUPPORT IT: IF IT FAILS, REMOVE IT", L3("A NVIDIA não dá suporte a isso: se falhar, desligue", "NVIDIA does not support it: if it fails, turn it off", "NVIDIA no lo soporta: si falla, desactívalo")),
        ("USING AMD FSR 3 FRAME GEN INSTEAD: 2X AT MOST", L3("Usando a geração de quadros FSR 3 da AMD: até 2x", "Using AMD FSR 3 frame generation instead: 2x at most", "Usando la generación de cuadros FSR 3 de AMD: hasta 2x")),
        ("FRAME GEN: AMD FSR 3 (CHOSEN IN F1), 2X AT MOST", L3("Geração de quadros: FSR 3 da AMD (escolhida no F1), até 2x", "Frame generation: AMD FSR 3 (chosen in F1), 2x at most", "Generación de cuadros: FSR 3 de AMD (elegida en F1), hasta 2x")),
        ("FSR 3 FRAME GEN NEEDS DLSS UPSCALING (ON)", L3("O FSR 3 precisa do DLSS ligado", "FSR 3 frame generation needs DLSS upscaling on", "El FSR 3 necesita el DLSS activado")),
        ("FRAME GEN OFF: FSR 3 NEEDS DLSS UPSCALING ON", L3("Geração de quadros desligada: o FSR 3 precisa do DLSS ligado", "Frame generation off: FSR 3 needs DLSS upscaling on", "Generación de cuadros desactivada: el FSR 3 necesita el DLSS activado")),
        ("NVIDIA DLSS FILES NOT FOUND (SIXMOON_STREAMLINE_DIR)", L3("Os arquivos de DLSS da NVIDIA não foram encontrados", "NVIDIA's DLSS files were not found", "No se encontraron los archivos de DLSS de NVIDIA")),
        ("THIS CARD HAS NO DLSS UPSCALING", L3("Esta placa não tem DLSS", "This card has no DLSS upscaling", "Esta tarjeta no tiene DLSS")),
        ("DLSS UPSCALING IS OFF: TURN IT ON IN F1 > DLSS", L3("O DLSS está desligado: ligue em F1, IMAGEM, DLSS", "DLSS upscaling is off: turn it on in F1, PICTURE, DLSS", "El DLSS está desactivado: actívalo en F1, IMAGEN, DLSS")),
        ("FRAME GEN OFF: AMD FSR 3 FILES NOT FOUND", L3("Geração de quadros desligada: os arquivos do FSR 3 da AMD não foram encontrados", "Frame generation off: AMD's FSR 3 files were not found", "Generación de cuadros desactivada: no se encontraron los archivos de FSR 3 de AMD")),
        ("(AMD FIDELITYFX DLLS, SIXMOON_FIDELITYFX_DIR)", L3("(as DLLs FidelityFX da AMD)", "(AMD's FidelityFX DLLs)", "(las DLL FidelityFX de AMD)")),
        ("F1 > MFG UNLOCKER (A MOD) GIVES IT ON RTX 20 AND 30", L3("F1, IMAGEM, MFG Unlocker (um mod): libera nas RTX 20 e 30", "F1, PICTURE, MFG Unlocker (a mod): unlocks it on RTX 20 and 30", "F1, IMAGEN, MFG Unlocker (un mod): lo libera en RTX 20 y 30")),
        ("FRAME GEN: DLSS DID NOT START (SEE THE LOG)", L3("Geração de quadros: o DLSS não iniciou (veja o log)", "Frame generation: DLSS did not start (see the log)", "Generación de cuadros: el DLSS no arrancó (mira el log)")),
    ];
    LINES.iter().find(|(english, _)| *english == line).map_or_else(|| line.to_owned(), |(_, t)| t.get(lang).to_owned())
}

/// The start's notice lines for the warm-up start ([`warmup_seconds`]).
pub(crate) fn warmup_notice(seconds: u64) -> Vec<String> {
    match lang() {
        Lang::Pt => vec![
            "PRIMEIRA VEZ DESTA VERSAO: UM AQUECIMENTO UNICO".to_owned(),
            format!("O JOGO REINICIA SOZINHO {seconds} SEGUNDOS DEPOIS DE"),
            "ENTRAR NO JOGO (APERTE A NA TELA DE TITULO)".to_owned(),
            "ACONTECE UMA VEZ POR VERSAO NOVA, E E NECESSARIO:".to_owned(),
            "SEM ISSO A PRIMEIRA VEZ FICA EM UNS 14 FPS".to_owned(),
            String::new(),
        ],
        Lang::Es => vec![
            "PRIMERA VEZ DE ESTA VERSION: UN CALENTAMIENTO UNICO".to_owned(),
            format!("EL JUEGO SE REINICIA SOLO {seconds} SEGUNDOS DESPUES DE"),
            "ENTRAR AL JUEGO (PULSA A EN LA PANTALLA DE TITULO)".to_owned(),
            "PASA UNA VEZ POR VERSION NUEVA, Y ES NECESARIO:".to_owned(),
            "SIN ESTO LA PRIMERA VEZ QUEDA EN UNOS 14 FPS".to_owned(),
            String::new(),
        ],
        Lang::En => vec![
            "FIRST START OF THIS VERSION: A ONE-TIME WARM-UP".to_owned(),
            format!("THE GAME RESTARTS BY ITSELF {seconds} SECONDS AFTER IT"),
            "LOADS INTO THE GAME (PRESS A AT THE TITLE SCREEN)".to_owned(),
            "THIS HAPPENS ONCE PER NEW VERSION, AND IS NEEDED:".to_owned(),
            "WITHOUT IT THE FIRST RUN STAYS AT ABOUT 14 FPS".to_owned(),
            String::new(),
        ],
    }
}

/// Starts `command_line` in a console window of its own, with that console's input and output.
/// (`std::process::Command` always hands its child this process's standard handles: the restarted
/// launcher then wrote into the old launcher's pipe and log, not its own window, and kept the old
/// launcher waiting on that pipe.)
fn new_console(command_line: &str, hidden: bool) -> std::io::Result<()> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        CREATE_NEW_CONSOLE, CREATE_NO_WINDOW, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW,
    };
    let mut line: Vec<u16> = command_line.encode_utf16().chain(Some(0)).collect();
    // SAFETY: plain structs, zero is their empty value.
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `line` is a writable, terminated UTF-16 string; no handles inherited; this
    // process's environment and folder.
    let made = unsafe {
        CreateProcessW(
            std::ptr::null(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            // Hidden: a console without a window, which the game started from it shares (it could
            // not hide a window it shares with the shell, 2026-12-01).
            if hidden { CREATE_NO_WINDOW } else { CREATE_NEW_CONSOLE },
            std::ptr::null(),
            std::ptr::null(),
            &startup,
            &mut process,
        )
    };
    if made == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the two handles CreateProcessW gave, closed once.
    unsafe {
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    Ok(())
}

/// Draws in a frame from which the warm-up's time counts: the game's scenes
/// (loading into the world: about 300, in the world: thousands), not its
/// title screen and menus (about 10).
const SCENE_DRAWS: u64 = 100;

/// Whether a change of `item` shows at once. Frame generation does when this run started with
/// it ready (the launcher asks for that whenever Streamline is there).
fn live(item: &Item) -> bool {
    item.live || (item.var == "SIXMOON_MENU_FRAMEGEN" && crate::streamline::framegen_live())
}

/// Whether the frame-rate line is shown at the top while the menu is closed
/// (`SIXMOON_FPS_LINE=1`: yes, off by default; the menu changes it).
fn fps_line_on() -> &'static AtomicBool {
    static ON: OnceLock<AtomicBool> = OnceLock::new();
    ON.get_or_init(|| AtomicBool::new(std::env::var_os("SIXMOON_FPS_LINE").is_some_and(|v| v == "1")))
}

/// That line: the frames rendered a second and, while frame generation shows more, those shown.
fn fps_line() -> Option<String> {
    if !fps_line_on().load(Ordering::Relaxed) {
        return None;
    }
    // The stats panel has that corner (F3), and says the same.
    if super::panel::shown().load(Ordering::Relaxed) {
        return None;
    }
    let fps = f64::from(super::METER_FPS_TENTHS.load(Ordering::Relaxed)) / 10.0;
    if fps <= 0.0 {
        return None;
    }
    Some(match crate::streamline::shown_per_frame() {
        1 => format!("FPS {fps:.0}"),
        per => format!("FPS {fps:.0}   FG {:.0}", fps * f64::from(per)),
    })
}

/// The index of `value` among the item's values (an unknown value: shown as
/// itself, at the end).
fn index_of(item: &Item, value: &str) -> Option<usize> {
    item.values.iter().position(|(v, _)| *v == value)
}

/// The settings that only NVIDIA's cards can use: DLSS and its model.
/// DLSS is off in `values` (`SIXMOON_MENU_DLSS=off`): frame generation then has nothing to run on.
fn dlss_off(values: &[String]) -> bool {
    ITEMS.iter().position(|i| i.var == "SIXMOON_MENU_DLSS").is_some_and(|at| values.get(at).is_some_and(|v| v == "off"))
}

fn needs_nvidia(item: &Item) -> bool {
    matches!(item.var, "SIXMOON_MENU_DLSS" | "SIXMOON_DLSS_PRESET")
}

/// Whether the graphics card is NVIDIA's (DLSS needs an RTX one, which
/// Streamline checks at the start). A card whose name is not known counts as
/// one: nothing is held back for want of a name.
fn nvidia_card() -> bool {
    static NVIDIA: OnceLock<bool> = OnceLock::new();
    *NVIDIA.get_or_init(|| crate::streamline::adapter_name().is_none_or(|n| n.to_ascii_uppercase().contains("NVIDIA")))
}

/// What the menu shows for `value`: its label, an unknown value as itself,
/// and a value the launcher did not set (a start without the launcher) as
/// "not set" rather than a blank.
fn shown_value(item: &Item, value: &str, lang: Lang) -> String {
    if needs_nvidia(item) && !nvidia_card() {
        return T.dlss_unavailable.get(lang).to_owned();
    }
    match index_of(item, value) {
        Some(i) => item.values[i].1.get(lang).to_owned(),
        None if value == DEFAULT_MARK => T.standard.get(lang).to_owned(),
        None if value.is_empty() => T.not_set.get(lang).to_owned(),
        None => value.to_owned(),
    }
}

/// What the F1 menu calls the value `var` had when the game started (the F3 panel: the mode,
/// the frame rate cap), in the menu's language; `None` for a setting it does not list.
pub(super) fn started_as(var: &str) -> Option<String> {
    let item = ITEMS.iter().find(|i| i.var == var)?;
    Some(shown_value(item, &get(var), ui_lang()))
}

/// A key pressed for the menu by other means (a pad, through the input
/// module): virtual-key codes as the keyboard's.
pub(crate) fn press(vk: u16) {
    keys().lock().unwrap_or_else(|e| e.into_inner()).push(vk);
}

/// Whether F1 is open, and whether a controller toggle is still to be taken (none here: a
/// pad's F1 goes into the same queue as the keyboard's).
pub fn settings_pad_capture() -> (bool, bool) {
    (crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed), false)
}

/// A key from GameInput's pad sampler (`None`: the pad went away, nothing to take back).
pub fn settings_pad_key(key: Option<u16>) {
    if let Some(vk) = key {
        press(vk);
    }
}

/// Keys pressed, gathered on a thread of their own every 10 ms: a frame
/// lasts 50 ms and more, and a short press would fall between two frames.
/// While set, the key thread reports the next key or mouse button pressed as
/// `CAPTURED | vk` (a binding being changed) instead of the watched keys.
static CAPTURE: AtomicBool = AtomicBool::new(false);
const CAPTURED: u16 = 0x1000;
/// A pad's open/close (both sticks clicked): the menu reopens as it was closed, the cheats panel
/// or the whole menu. And a pad's Y: the whole menu and the cheats panel swapped (the input
/// module's `menu_pad`).
const PAD_TOGGLE: u16 = 0x2001;
const PAD_SWAP: u16 = 0x2002;

/// The keys typed into the cheats' search while the menu is open: Backspace, Space, the digits
/// (and the keypad's), the letters.
fn typed_key(vk: u8) -> bool {
    matches!(vk, 0x08 | 0x20 | 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x69)
}

/// The character a typed key stands for (not Backspace).
fn typed_char(vk: u16) -> Option<char> {
    match vk {
        0x20 => Some(' '),
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(u32::from(vk)).map(|c| c.to_ascii_lowercase()),
        0x60..=0x69 => char::from_u32(u32::from(vk - 0x30)),
        _ => None,
    }
}

fn keys() -> &'static Mutex<Vec<u16>> {
    static KEYS: OnceLock<Mutex<Vec<u16>>> = OnceLock::new();
    KEYS.get_or_init(|| {
        let _ = std::thread::Builder::new().name("settings menu keys".into()).spawn(|| {
            const WATCHED: [u16; 12] = [VK_F1, VK_F4, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_ESCAPE, VK_TAB, VK_PRIOR, VK_NEXT, VK_LBUTTON];
            let mut was = [false; WATCHED.len()];
            let mut all_was = [false; 256];
            loop {
                std::thread::sleep(Duration::from_millis(10));
                let mut process = 0;
                // SAFETY: plain queries; room for the answer.
                unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
                let ours = process == std::process::id();
                let capturing = CAPTURE.load(Ordering::Relaxed);
                if capturing {
                    // Every key and mouse button (not the generic Shift/Ctrl/Alt, which the
                    // left/right ones stand for; not F1 and F4, the menu's own).
                    for vk in 1..=0xFE_u8 {
                        // SAFETY: a plain query.
                        let down = ours && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
                        let skip = matches!(vk, 3 | 7 | 0x0A..=0x0C | 0x10..=0x12 | 0x70 | 0x73);
                        if down && !all_was[vk as usize] && !skip {
                            keys().lock().unwrap_or_else(|e| e.into_inner()).push(CAPTURED | u16::from(vk));
                            CAPTURE.store(false, Ordering::Relaxed);
                        }
                        all_was[vk as usize] = down;
                    }
                }
                for (i, &vk) in WATCHED.iter().enumerate() {
                    // SAFETY: a plain query.
                    let down = ours && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
                    if down && !was[i] && !capturing {
                        keys().lock().unwrap_or_else(|e| e.into_inner()).push(vk);
                    }
                    was[i] = down;
                }
                if !capturing {
                    // Letters for the cheats' search, while the menu is open (not with Ctrl or Alt).
                    // SAFETY: plain queries.
                    let typing = ours
                        && crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed)
                        && unsafe { GetAsyncKeyState(0x11) } >= 0
                        && unsafe { GetAsyncKeyState(0x12) } >= 0;
                    for vk in 1..=0xFE_u8 {
                        // SAFETY: a plain query.
                        let down = ours && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
                        if typing && down && !all_was[vk as usize] && typed_key(vk) {
                            keys().lock().unwrap_or_else(|e| e.into_inner()).push(u16::from(vk));
                        }
                        all_was[vk as usize] = down;
                    }
                }
            }
        });
        Mutex::new(Vec::new())
    })
}

/// A row of the controls: a key the layer binds to the stand-in pad's action
/// (`action`: an index into [`ACTIONS`], which the player may rebind), or a
/// fixed part (`action` none: `key` names it).
struct Key {
    key: &'static str,
    action: Option<usize>,
    what: L3,
}

const fn key(key: &'static str, pt: &'static str, en: &'static str, es: &'static str) -> Key {
    Key { key, action: None, what: L3(pt, en, es) }
}

const fn bind(action: usize, pt: &'static str, en: &'static str, es: &'static str) -> Key {
    Key { key: "", action: Some(action), what: L3(pt, en, es) }
}

/// The pad's buttons as `bindings.ini` names them (the mouse and keyboard of
/// `sixmoon-hle`'s `gameinput::mnk`), and the key each has first by default.
const ACTIONS: [(&str, u8); 24] = [
    ("Menu", 0x1B), ("View", b'M'), ("A", 0x20), ("B", b'C'), ("X", b'R'), ("Y", b'F'),
    ("DpadUp", 0x26), ("DpadDown", 0x28), ("DpadLeft", 0x25), ("DpadRight", 0x27),
    ("LB", 0x09), ("RB", b'Q'), ("LS", 0x10), ("RS", 0x04),
    ("LT", 0x02), ("RT", 0x01),
    ("MoveLeft", b'A'), ("MoveRight", b'D'), ("MoveUp", b'W'), ("MoveDown", b'S'),
    ("LookUp", b'I'), ("LookDown", b'K'), ("LookLeft", b'J'), ("LookRight", b'L'),
];

/// `bindings.ini`: the file `SIXMOON_MNK_BINDINGS` names (`sixmoon play` and the launcher
/// set it with mouse and keyboard on).
fn bindings_file() -> Option<std::path::PathBuf> {
    std::env::var_os("SIXMOON_MNK_BINDINGS").filter(|v| !v.is_empty()).map(Into::into)
}

/// A key as `bindings.ini` writes it ([`key_written`]) read back, as `gameinput::mnk` reads it.
fn key_read(name: &str) -> Option<u8> {
    let name = name.trim().to_ascii_uppercase();
    if name.len() == 1 && name.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(name.as_bytes()[0]);
    }
    if let Some(hex) = name.strip_prefix("0X") {
        return u8::from_str_radix(hex, 16).ok().filter(|v| *v > 0 && *v < 255);
    }
    Some(match name.as_str() {
        "MOUSE1" => 1,
        "MOUSE2" => 2,
        "MOUSE3" => 4,
        "MOUSE4" => 5,
        "MOUSE5" => 6,
        "WHEELUP" => 0x0E,
        "WHEELDOWN" => 0x0F,
        "BACKSPACE" => 8,
        "TAB" => 9,
        "ENTER" => 13,
        "SHIFT" => 16,
        "CTRL" => 17,
        "ALT" => 18,
        "ESC" => 27,
        "SPACE" => 32,
        "LEFT" => 37,
        "UP" => 38,
        "RIGHT" => 39,
        "DOWN" => 40,
        _ => return None,
    })
}

/// The name `bindings.ini` takes for the key `vk`.
fn key_written(vk: u8) -> String {
    match vk {
        1 => "Mouse1".into(),
        2 => "Mouse2".into(),
        4 => "Mouse3".into(),
        5 => "Mouse4".into(),
        6 => "Mouse5".into(),
        8 => "Backspace".into(),
        9 => "Tab".into(),
        13 => "Enter".into(),
        16 | 0xA0 | 0xA1 => "Shift".into(),
        17 | 0xA2 | 0xA3 => "Ctrl".into(),
        18 | 0xA4 | 0xA5 => "Alt".into(),
        27 => "Esc".into(),
        32 => "Space".into(),
        37 => "Left".into(),
        38 => "Up".into(),
        39 => "Right".into(),
        40 => "Down".into(),
        b'A'..=b'Z' | b'0'..=b'9' => (vk as char).to_string(),
        _ => format!("0x{vk:02X}"),
    }
}

/// The keys of `bindings.ini`'s line for `action`, as written (none: the line is not there).
fn bound_keys(action: usize) -> Vec<String> {
    let name = ACTIONS[action].0;
    let text = bindings_file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case(name))
        .map(|(_, v)| v.split(',').map(|k| k.trim().to_owned()).filter(|k| !k.is_empty()).collect())
        .unwrap_or_default()
}

/// The key bound to `action` first: `bindings.ini`'s, else the default.
fn bound(action: usize) -> u8 {
    bound_keys(action).first().and_then(|k| key_read(k)).unwrap_or(ACTIONS[action].1)
}

/// What the key `vk` is called (Windows' own name in the system's language,
/// the mouse's buttons ours), upper case.
fn key_name(vk: u8, lang: Lang) -> String {
    match vk {
        1 | 2 | 4 | 5 | 6 => return T.mouse_buttons[match vk { 1 => 0, 2 => 1, 4 => 2, 5 => 3, _ => 4 }].get(lang).to_owned(),
        _ => {}
    }
    // SAFETY: plain queries; room for the name.
    let name = unsafe {
        let scan = MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC_EX);
        let extended = if scan & 0xFF00 == 0xE000 { 1 << 24 } else { 0 };
        let mut buffer = [0u16; 64];
        let n = GetKeyNameTextW((((scan & 0xFF) << 16) | extended) as i32, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..n.max(0) as usize])
    };
    if name.trim().is_empty() { format!("VK {vk:02X}") } else { name.to_uppercase() }
}

/// The controls, by section: the pad's buttons as `bindings.ini` binds them ([`ACTIONS`]),
/// with what each does in the game (its own controller screens), and the fixed parts.
#[rustfmt::skip]
const CONTROLS: &[(L3, &[Key])] = &[
    (L3("ANDAR", "MOVING", "MOVERSE"), &[
        bind(18, "Para frente (no carro: acelerar)", "Forward (in a car: throttle)", "Adelante (en el coche: acelerar)"),
        bind(19, "Para trás (no carro: frear / ré)", "Back (in a car: brake / reverse)", "Atrás (en el coche: frenar / marcha atrás)"),
        bind(16, "Para a esquerda", "Left", "Izquierda"),
        bind(17, "Para a direita", "Right", "Derecha"),
        bind(12, "Correr · buzina/nitro · trem de pouso · nadar mais rápido (L3)", "Sprint · horn/nitro · landing gear · swim faster (L3)", "Correr · bocina/nitro · tren de aterrizaje · nadar más rápido (L3)"),
        bind(2, "Pular/escalar · freio de mão · emergir · abrir paraquedas · esquivar (A)", "Jump/climb · handbrake · surface · open parachute · dodge (A)", "Saltar/escalar · freno de mano · emerger · abrir paracaídas · esquivar (A)"),
        bind(3, "Agachar · farol · virar à direita no avião · pulo na bicicleta (B)", "Crouch · headlights · yaw right in a plane · bunny hop (B)", "Agacharse · faros · girar a la derecha en avión · salto en bici (B)"),
    ]),
    (L3("CÂMERA E ARMA", "CAMERA AND WEAPON", "CÁMARA Y ARMA"), &[
        key("MOUSE", "Girar a câmera (mouse 1 para 1; sensibilidade acima)", "Turn the camera (1:1 mouse; sensitivity above)", "Girar la cámara (ratón 1:1; sensibilidad arriba)"),
        bind(20, "Câmera para cima, sem o mouse (analógico direito)", "Camera up, without the mouse (right stick)", "Cámara arriba, sin el ratón (stick derecho)"),
        bind(21, "Câmera para baixo", "Camera down", "Cámara abajo"),
        bind(22, "Câmera para a esquerda", "Camera left", "Cámara a la izquierda"),
        bind(23, "Câmera para a direita", "Camera right", "Cámara a la derecha"),
        bind(15, "Atirar · acelerar (RT)", "Fire · throttle (RT)", "Disparar · acelerar (RT)"),
        bind(14, "Mirar/interagir · frear (LT)", "Aim/interact · brake (LT)", "Apuntar/interactuar · frenar (LT)"),
        bind(10, "Sacar/guardar arma · inventário (LB)", "Draw/holster · inventory (LB)", "Sacar/guardar arma · inventario (LB)"),
        bind(11, "Proteger-se · arremessar rápido · atirar no veículo · mergulhar (RB)", "Take cover · quick throw · fire from a vehicle · dive (RB)", "Cubrirse · lanzar rápido · disparar desde el vehículo · bucear (RB)"),
        bind(13, "Olhar para trás (R3)", "Look behind (R3)", "Mirar atrás (R3)"),
    ]),
    (L3("AÇÕES", "ACTIONS", "ACCIONES"), &[
        bind(5, "Interagir · sair do veículo · troca rápida de arma (Y)", "Interact · leave the vehicle · quick weapon swap (Y)", "Interactuar · salir del vehículo · cambio rápido de arma (Y)"),
        bind(4, "Corpo a corpo · socar/chutar · virar à esquerda no avião (X)", "Melee · punch/kick · yaw left in a plane (X)", "Cuerpo a cuerpo · golpear/patear · girar a la izquierda en avión (X)"),
    ]),
    (L3("MENUS E DIRECIONAL", "MENUS AND D-PAD", "MENÚS Y CRUCETA"), &[
        bind(0, "Pausar (Menu)", "Pause (Menu)", "Pausa (Menú)"),
        bind(1, "Mapa (View)", "Map (View)", "Mapa (View)"),
        bind(6, "Celular (direcional para cima)", "Phone (d-pad up)", "Teléfono (cruceta arriba)"),
        bind(7, "Objetivo/minimapa (para baixo)", "Objective/minimap (down)", "Objetivo/minimapa (abajo)"),
        bind(8, "Rádio · seta esquerda do carro (para a esquerda)", "Radio · left turn signal (left)", "Radio · intermitente izquierdo (izquierda)"),
        bind(9, "Seta direita do carro · parceiro (para a direita)", "Right turn signal · partner (right)", "Intermitente derecho · compañero (derecha)"),
        key("F1", "Este menu", "This menu", "Este menú"),
        key("F4", "Cheats no canto direito, com o jogo à vista", "Cheats at the right, with the game in view", "Trucos a la derecha, con el juego a la vista"),
        key("Y", "No controle, com o menu aberto: troca o menu e os cheats", "On a pad, the menu open: swaps the menu and the cheats", "Con mando, el menú abierto: cambia el menú y los trucos"),
        key("F3", "Painel de números da camada", "The layer's stats panel", "Panel de números de la capa"),
    ]),
];

/// Whether the menu's "Mouse and keyboard" (`SIXMOON_MNK`) is on: the keys of `bindings.ini`
/// and the mouse sensitivity are only shown (and changed) then, as in the launcher.
static MNK_SHOWN: AtomicBool = AtomicBool::new(false);

/// Notes `values`' `SIXMOON_MNK` for [`rows_of`].
fn note_mnk(values: &[String]) {
    let on = ITEMS.iter().zip(values).any(|(item, v)| item.var == "SIXMOON_MNK" && v == "1");
    MNK_SHOWN.store(on, Ordering::Relaxed);
}

/// The rows of a tab: the items in it, then the controls (in that tab) or
/// the actions (in the last tab). Without "Mouse and keyboard" the controls tab holds neither
/// the keys nor the mouse sensitivity.
fn rows_of(tab: usize) -> Vec<Row> {
    let mnk = MNK_SHOWN.load(Ordering::Relaxed);
    let mut rows: Vec<Row> = ITEMS
        .iter()
        .enumerate()
        .filter(|(_, i)| i.tab == tab && (mnk || i.var != "SIXMOON_MOUSE_SENS"))
        .map(|(i, _)| Row::Item(i))
        .collect();
    if tab == CONTROLS_TAB && mnk {
        for (section, (_, keys)) in CONTROLS.iter().enumerate() {
            rows.push(Row::Head(section));
            rows.extend((0..keys.len()).map(|k| Row::Key(section, k)));
        }
    }
    if tab == ACTIONS_TAB {
        rows.extend((0..T.actions.len()).map(Row::Action));
    }
    if tab == ACHIEVEMENTS_TAB {
        rows.extend((0..crate::achieve::all().len()).map(Row::Achievement));
    }
    if tab == CHEATS_TAB {
        rows.extend((0..crate::cheats::entries(crate::cheats::page()).len()).map(Row::Cheat));
    }
    rows
}

/// How many lines Left and Right move in a long list of the Cheats tab.
const CHEAT_LIST_PAGE: usize = 10;

/// Line `n` of the Cheats page shown.
fn cheat_entry(n: usize) -> Option<crate::cheats::Entry> {
    crate::cheats::entries(crate::cheats::page()).get(n).copied()
}

/// The cheats module's number for a language.
fn lang_index(lang: Lang) -> usize {
    match lang {
        Lang::Pt => 0,
        Lang::En => 1,
        Lang::Es => 2,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    Item(usize),
    Action(usize),
    /// A section heading of the controls (not picked).
    Head(usize),
    /// A key of section `.0`, number `.1`.
    Key(usize, usize),
    /// An achievement, by its place in `crate::achieve::all` (read only).
    Achievement(usize),
    /// A line of the Cheats page shown, by its place in `crate::cheats::entries`.
    Cheat(usize),
}

impl Row {
    fn pickable(self) -> bool {
        !matches!(self, Row::Head(_))
    }
}

/// The first row to show of `len`, `max` at a time, so that the pick `at` is shown: the list
/// stays where it was (`top`) while the pick is among the rows shown, and moves only as far as
/// needed when it leaves them. Before, the pick sat in the middle, so the pointer resting on a
/// low row picked it, the list moved under the pointer, and the next row was picked: the list
/// ran down by itself (srmoon, 04/12).
fn shown_from(top: usize, at: usize, len: usize, max: usize) -> usize {
    let max = max.max(1);
    let top = if at < top { at } else if at >= top + max { at + 1 - max } else { top };
    top.min(len.saturating_sub(max))
}

/// The next pickable row from `at` in direction `step` (+1 / -1), wrapping.
fn step_rows(rows: &[Row], at: usize, step: isize) -> usize {
    let n = rows.len();
    if n == 0 {
        return 0;
    }
    let mut i = at;
    for _ in 0..n {
        i = (i as isize + step).rem_euclid(n as isize) as usize;
        if rows[i].pickable() {
            return i;
        }
    }
    at
}

/// What a click on a part of the painted menu does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Click {
    Tab(usize),
    Row(usize),
    Less(usize),
    More(usize),
    Save,
    Yes,
    No,
}

/// A part of the painted menu that takes a click: its box in canvas pixels.
#[derive(Clone, Copy, Debug)]
struct Hit {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    click: Click,
}

impl Hit {
    fn holds(&self, (px, py): (i32, i32)) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

/// The mouse pointer in the picture's pixels (`canvas`: its size), while our
/// window is the foreground one: the window's client pixels scaled, since the
/// picture may be larger or smaller than the window (a 4K picture in a 1440p
/// window).
fn pointer(canvas: (u32, u32)) -> Option<(i32, i32)> {
    let mut process = 0;
    let mut point = POINT { x: 0, y: 0 };
    let mut client = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: plain queries; room for the answers.
    unsafe {
        let window = GetForegroundWindow();
        GetWindowThreadProcessId(window, &mut process);
        if process != std::process::id()
            || GetCursorPos(&mut point) == 0
            || ScreenToClient(window, &mut point) == 0
            || GetClientRect(window, &mut client) == 0
        {
            return None;
        }
    }
    let (cw, ch) = ((client.right - client.left).max(1), (client.bottom - client.top).max(1));
    Some((
        (i64::from(point.x) * i64::from(canvas.0) / i64::from(cw)) as i32,
        (i64::from(point.y) * i64::from(canvas.1) / i64::from(ch)) as i32,
    ))
}

/// Whether the system's pointer is hidden (the mouse captured: mouse look or
/// `SIXMOON_MOUSE_CAPTURE=1`), so the menu draws one of its own.
fn pointer_hidden() -> bool {
    get("SIXMOON_MOUSE_CAPTURE") == "1" || get("SIXMOON_MOUSE_LOOK").trim().parse::<f32>().is_ok_and(|v| v > 0.0)
}

// ---- colours of the game's menus ----
const PANEL: Rgba = Rgba(42, 26, 60, 236);
const PANEL_DARK: Rgba = Rgba(26, 16, 38, 236);
const WHITE: Rgba = Rgba(255, 255, 255, 255);
const DIM: Rgba = Rgba(214, 200, 228, 255);
const INK: Rgba = Rgba(34, 22, 48, 255);
const PINK: Rgba = Rgba(243, 93, 170, 255);
/// An achievement reached.
const GOLD: Rgba = Rgba(252, 211, 77, 255);
const TAB_OFF: Rgba = Rgba(255, 255, 255, 48);
const TAB_OVER: Rgba = Rgba(255, 255, 255, 110);
const BAR: Rgba = Rgba(255, 255, 255, 230);
const KEYCAP: Rgba = Rgba(255, 255, 255, 255);

/// The menu of a presenter.
pub(super) struct Menu {
    /// The values chosen, by item (as at start until changed).
    values: Vec<String>,
    /// The values as last saved (a change since then is marked), and as this run started
    /// (a change since then that is not live needs a restart).
    started: Vec<String>,
    at_start: Vec<String>,
    /// The tab shown and the row picked in it.
    tab: usize,
    at: usize,
    note: String,
    changed: bool,
    /// What the canvas holds: the frame-rate line, or (none) the menu; and when
    /// the line was last painted (it changes at most twice a second: a paint is
    /// a whole picture uploaded).
    painted: Option<String>,
    line_at: Option<std::time::Instant>,
    overlay: Option<Overlay>,
    canvas: Option<Canvas>,
    failed: bool,
    /// The clickable parts of the last paint, and where the pointer was last seen.
    hits: Vec<Hit>,
    pointer: Option<(i32, i32)>,
    /// The first row the list shows. It moves only when the pick leaves the rows shown, so a
    /// pointer resting on the last row does not scroll the list (the wheel and the keys do).
    top: usize,
    /// Where the pointer was drawn while the menu is closed (the mouse's menu mode).
    cursor_painted: Option<(i32, i32)>,
    /// The start's notice (the card, the frame generation, the warm-up), its lines and when it
    /// was first shown, and whether the canvas holds it.
    notice: Vec<String>,
    notice_since: Option<std::time::Instant>,
    notice_painted: bool,
    /// The alert shown now (`crate::alert`) and since when, and whether the canvas holds it.
    alert: Option<(crate::alert::Kind, std::time::Instant)>,
    alert_painted: bool,
    /// The achievement card shown now (`crate::achieve`) and since when, and whether the canvas
    /// holds it.
    toast: Option<(crate::achieve::Toast, std::time::Instant)>,
    toast_painted: bool,
    /// The question "restart now?" is shown (after a save that needs one).
    asking: bool,
    /// The question at the start "preload the shaders?" is shown, or was asked already.
    asking_preload: bool,
    /// The question asks for a preload again: the pipelines outgrew the
    /// last one ([`crate::shader_cache::preload_outgrown`]).
    preload_again: bool,
    preload_asked: bool,
    /// The recommended settings are shown (asked at the first start, before the preload), or were already.
    asking_recommend: bool,
    recommend_asked: bool,
    pc: Option<Pc>,
    /// The binding being changed (an index into `ACTIONS`): the next key pressed takes it.
    capturing: Option<usize>,
    /// Bindings changed in this run, saved with the settings.
    bindings: Vec<(String, String)>,
    /// Shown as F4 shows it: only the Cheats tab, in a panel at the right of the picture, the
    /// game seen beside it (as a trainer's own menu is).
    side: bool,
    /// The menu was last closed from the cheats panel (a pad reopens it so).
    last_side: bool,
}

impl Menu {
    /// Whether item `i` was changed in this run and the change waits for the next start (this
    /// run keeps what it started with: the menu shows the setting chosen, not the one in use).
    fn waits_for_restart(&self, i: usize) -> bool {
        !live(&ITEMS[i]) && self.values[i] != self.at_start[i]
    }

    pub(super) fn new() -> Menu {
        // Start the key thread now: F1 must be seen while the menu is closed.
        let _ = keys();
        // `SIXMOON_MENU_OPEN=1`: shown from the start (to look at it in a run nobody presses keys in).
        if std::env::var_os("SIXMOON_MENU_OPEN").is_some_and(|v| v == "1") {
            crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
        }
        let values: Vec<String> = ITEMS.iter().map(|i| get(i.var)).collect();
        note_mnk(&values);
        let notice = start_notice();
        Menu { started: values.clone(), at_start: values.clone(), values, tab: 0, at: 0, note: String::new(), changed: true, painted: None, line_at: None, overlay: None, canvas: None, failed: false, hits: Vec::new(), pointer: None, top: 0, cursor_painted: None, notice, notice_since: None, notice_painted: false, alert: None, alert_painted: false, toast: None, toast_painted: false, asking: false, asking_preload: false, preload_again: false, preload_asked: false, asking_recommend: false, recommend_asked: false, pc: None, capturing: None, bindings: Vec::new(), side: false, last_side: false }
    }

    fn open() -> bool {
        crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed)
    }

    /// The picture's size (the canvas's; the window's client area is scaled to it).
    fn size(&self) -> (u32, u32) {
        self.canvas.as_ref().map_or((1, 1), |c| (c.w, c.h))
    }

    /// Changes item `i` by `step` (+1 / -1) through its values.
    fn change(&mut self, i: usize, step: isize) {
        let item = &ITEMS[i];
        if needs_nvidia(item) && !nvidia_card() {
            self.note = T.dlss_nvidia_only.get(lang()).to_owned();
            return;
        }
        if locked_by_mode(item) && mode_of(&self.values).is_some() {
            self.note = T.preset_locked.get(lang()).to_owned();
            return;
        }
        // Frame generation runs on DLSS's upscaling: with DLSS off it stays off.
        if item.var == "SIXMOON_MENU_FRAMEGEN" && dlss_off(&self.values) {
            self.note = T.framegen_needs_dlss.get(lang()).to_owned();
            return;
        }
        let n = item.values.len() as isize;
        let now = index_of(item, &self.values[i]).map_or(-1, |x| x as isize);
        let next = if now < 0 { if step > 0 { 0 } else { n - 1 } } else { (now + step).rem_euclid(n) };
        self.values[i] = item.values[next as usize].0.to_owned();
        // DLSS off takes frame generation off with it (shown off, not left at 2x unused).
        if item.var == "SIXMOON_MENU_DLSS"
            && dlss_off(&self.values)
            && let Some(fg) = ITEMS.iter().position(|i| i.var == "SIXMOON_MENU_FRAMEGEN")
        {
            self.values[fg] = "0".to_owned();
        }
        if live(item) {
            self.apply_live(i);
        }
        self.note.clear();
        if item.var == PRESET {
            self.apply_mode();
        }
        if item.var == "SIXMOON_MNK" {
            note_mnk(&self.values);
            if !MNK_SHOWN.load(Ordering::Relaxed) {
                self.note = T.keys_need_mnk.get(lang()).to_owned();
            }
            self.at = self.at.min(rows_of(self.tab).len().saturating_sub(1));
        }
    }

    /// The settings of the mode picked ([`presets`]), into the menu's values.
    fn apply_mode(&mut self) {
        let Some(mode) = mode_of(&self.values).map(str::to_owned) else { return };
        let pc = self.pc.clone().unwrap_or_else(Pc::read);
        // Everything in the tabs a mode locks goes back to its default first: a light or speed
        // setting changed before (a lifted shadow, a slower relay) stayed under the lock, and the
        // player could not change it back (a playtest of 2026-12-01). The light a mode leaves free
        // ([`FREE_IN_MODES`]) goes back too: picking a mode puts the light back, as the launcher's
        // mode does (srmoon, 6 December 2026); it can be changed again after.
        for (i, item) in ITEMS.iter().enumerate() {
            if locked_by_mode(item) || FREE_IN_MODES.contains(&item.var) {
                self.values[i] = DEFAULT_MARK.to_owned();
            }
        }
        for (name, values) in presets(&pc) {
            if name != mode {
                continue;
            }
            for (var, value) in values {
                if let Some(at) = ITEMS.iter().position(|item| item.var == var) {
                    self.values[at] = value.to_owned();
                }
            }
        }
    }

    /// A setting the build reads at each use: changed in this run's environment at once.
    fn apply_live(&self, i: usize) {
        let (var, value) = (ITEMS[i].var, &self.values[i]);
        // SAFETY: the variables changed here are read by this build with
        // std::env::var at each use; Windows' environment block is locked by
        // the process heap's routines, and std holds its own lock.
        unsafe {
            if value.is_empty() {
                std::env::remove_var(var);
            } else {
                std::env::set_var(var, value);
            }
        }
        match var {
            // Off (0) or the frames shown for each one rendered, from the next present on.
            "SIXMOON_MENU_FRAMEGEN" => crate::streamline::set_framegen(value.parse().unwrap_or(0)),
            "SIXMOON_FPS_LINE" => fps_line_on().store(value != "0", Ordering::Relaxed),
            "SIXMOON_PANEL" => super::panel::shown().store(value == "1", Ordering::Relaxed),
            "SIXMOON_ADVISOR" => super::panel::advisor_shown().store(value == "1", Ordering::Relaxed),
            // the input module takes it at its next poll
            "SIXMOON_MOUSE_SENS" => {
                let v = value.parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.0015);
                crate::MOUSE_SENS_MENU.store(v.to_bits(), Ordering::Relaxed);
            }
            // The languages: the menu paints itself again in its own.
            LANG_VAR | UI_LANG_VAR => {}
            _ => {}
        }
    }

    /// Writes the changed values over those in the settings file.
    fn save(&mut self) -> bool {
        let Some(path) = settings_file() else {
            self.note = T.no_folder.get(lang()).to_owned();
            return false;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut kept: Vec<(String, String)> = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())))
            .filter(|(k, _)| k.starts_with("SIXMOON_"))
            .collect();
        for (i, item) in ITEMS.iter().enumerate() {
            if self.values[i] == self.started[i] {
                continue;
            }
            kept.retain(|(k, _)| k != item.var);
            if self.values[i] != DEFAULT_MARK {
                kept.push((item.var.to_owned(), self.values[i].clone()));
            }
        }
        for (var, value) in &self.bindings {
            kept.retain(|(k, _)| k != var);
            kept.push((var.clone(), value.clone()));
        }
        let mut text = String::from("# Saved by the F1 menu; applied over the play settings at every start (an empty value: unset).\r\n");
        for (k, v) in &kept {
            text.push_str(&format!("{k}={v}\r\n"));
        }
        match std::fs::write(&path, text) {
            Ok(()) => {
                tracing::info!(path = %path.display(), "settings menu: saved");
                self.started = self.values.clone();
                self.note = if std::env::var_os("SIXMOON_MENU_FILE").is_some() {
                    T.saved_next.get(lang())
                } else {
                    // Started some other way (a script, another launcher): the file `sixmoon play`
                    // reads at every start, which this start did not.
                    T.saved_when_exe.get(lang())
                }
                .to_owned();
                true
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: not saved");
                self.note = T.not_saved.get(lang()).to_owned();
                false
            }
        }
    }

    /// Saves what changed, then closes the title's window as its close button does.
    fn quit(&mut self) {
        if self.values != self.started || !self.bindings.is_empty() {
            self.save();
        }
        tracing::info!("settings menu: quit the game");
        crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);
        if !super::close_title_window() {
            tracing::warn!("settings menu: no window of the game to close");
        }
    }

    /// Starts the launcher again in a new console, a few seconds on, and ends this run.
    /// `preload`: the launcher makes every shader first (`SIXMOON_PRELOAD=1`, for that start alone).
    fn restart(&mut self, preload: bool) {
        let Some(play) = std::env::var_os("SIXMOON_MENU_PLAY") else {
            self.note = T.saved_start_yourself.get(lang()).to_owned();
            return;
        };
        let play = play.to_string_lossy().replace('\'', "''");
        let args = get("SIXMOON_MENU_ARGS");
        // The preload is asked by SIXMOON_PRELOAD=1, which both launchers read (sixmoon.exe's is
        // `--preload`, the script's `-Preload`: the script's flag given to sixmoon.exe was refused,
        // and the window closed before it could be read, 2026-11-27). A launcher that fails keeps
        // its window until Enter.
        // The window of commands only when the player asked to see them (the launcher's "show the
        // command windows"); a start that fails then keeps its window until Enter.
        let shown = std::env::var_os("SIXMOON_SHOW_CONSOLE").is_some_and(|v| v == "1");
        let command = format!(
            "Start-Sleep 3; {}& '{play}' {args}{}",
            if preload { "$env:SIXMOON_PRELOAD='1'; " } else { "" },
            if shown { "; if ($LASTEXITCODE) { Read-Host 'The start failed (see above). Press Enter to close this window' }" } else { "" }
        );
        match new_console(&format!("powershell.exe -NoProfile -ExecutionPolicy Bypass -Command \"{}\"", command.replace('"', "\\\"")), !shown) {
            Ok(()) => {
                tracing::info!(command, preload, "settings menu: restarting");
                // Ended at once: std::process::exit runs the DLLs' unloading, which with
                // Streamline loaded did not come back (a windowless leftover process).
                // SAFETY: this process, with nothing of its own left to save.
                unsafe {
                    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
                    TerminateProcess(GetCurrentProcess(), 0);
                }
                std::process::exit(0);
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: restart failed");
                self.note = T.restart_failed.get(lang()).to_owned();
            }
        }
    }

    /// The warm-up start ([`warmup_seconds`]): once the game has drawn whole
    /// scenes for that long, this exe is marked as warmed up
    /// (`SIXMOON_WARMUP_MARK`) and the game starts again. The time counts
    /// from the first frame of [`SCENE_DRAWS`] draws or more, not from the
    /// start: a player who waited on the title screen ("press A", about ten
    /// draws a frame) was restarted after 20 seconds and still had the 14 fps
    /// first run after it (2026-11-27).
    fn warmup(&mut self) {
        static BEGAN: OnceLock<std::time::Instant> = OnceLock::new();
        static DONE: AtomicBool = AtomicBool::new(false);
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let Some(seconds) = warmup_seconds() else { return };
        if DONE.load(Ordering::Relaxed) {
            return;
        }
        // Not while a question of the start is up, or about to be (they come first).
        if self.asking_recommend || self.asking_preload || !self.recommend_asked || !self.preload_asked || Self::open() {
            return;
        }
        let ever = crate::list::draws_ever();
        let this_frame = ever.saturating_sub(LAST.swap(ever, Ordering::Relaxed));
        if BEGAN.get().is_none() && this_frame < SCENE_DRAWS {
            return;
        }
        if BEGAN.get_or_init(std::time::Instant::now).elapsed() < Duration::from_secs(seconds) {
            return;
        }
        DONE.store(true, Ordering::Relaxed);
        let mark = std::path::PathBuf::from(get("SIXMOON_WARMUP_MARK"));
        if !mark.as_os_str().is_empty() {
            if let Some(dir) = mark.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&mark, "this sixmoon.exe was warmed up (its first start, then a restart)\r\n");
        }
        tracing::info!(seconds, mark = %mark.display(), "first start of this sixmoon.exe: warmed up; the game starts again");
        self.restart(false);
    }

    /// Removes the settings file: the launcher's own settings at the next start.
    fn reset(&mut self) {
        if let Some(path) = settings_file() {
            let _ = std::fs::remove_file(path);
        }
        self.note = T.reset_done.get(lang()).to_owned();
    }

    /// Changes a setting and saves it at once: many players changed settings and closed the
    /// menu without the save lines, and lost them. The save lines stay (and restart, preload).
    fn change_and_save(&mut self, i: usize, step: isize) {
        self.change(i, step);
        if self.save() && live(&ITEMS[i]) {
            self.note = T.saved_now.get(lang()).to_owned();
        }
    }

    /// A frame was presented: the keys pressed and the mouse moved since the last one.
    pub(super) fn frame(&mut self) {
        self.warmup();
        self.maybe_ask_recommend();
        self.maybe_ask_preload();
        let pressed = std::mem::take(&mut *keys().lock().unwrap_or_else(|e| e.into_inner()));
        for vk in pressed {
            let open = Self::open();
            if let Some(action) = self.capturing {
                if vk & CAPTURED != 0 {
                    let key = (vk & 0xFF) as u8;
                    if u16::from(key) != VK_ESCAPE {
                        self.bind(action, key);
                    }
                    self.capturing = None;
                    CAPTURE.store(false, Ordering::Relaxed);
                }
                self.changed = true;
                continue;
            }
            if vk & CAPTURED != 0 {
                continue;
            }
            let dialog = self.asking || self.asking_preload || self.asking_recommend;
            let vk = match vk {
                PAD_TOGGLE if open && !dialog => if self.side { VK_F4 } else { VK_F1 },
                PAD_TOGGLE if !open && self.last_side => VK_F4,
                PAD_TOGGLE => VK_F1,
                PAD_SWAP if open && !dialog => if self.side { VK_F1 } else { VK_F4 },
                PAD_SWAP => continue,
                vk => vk,
            };
            if open && self.asking_recommend {
                match vk {
                    VK_RETURN => self.answer_recommend(true),
                    VK_ESCAPE | VK_F1 => self.answer_recommend(false),
                    VK_LBUTTON => {
                        if let Some(p) = pointer(self.size()) {
                            self.pointer = Some(p);
                            match self.hits.iter().find(|h| h.holds(p)).map(|h| h.click) {
                                Some(Click::Yes) => self.answer_recommend(true),
                                Some(Click::No) => self.answer_recommend(false),
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
                self.changed = true;
                continue;
            }
            if open && self.asking_preload {
                match vk {
                    VK_RETURN => self.answer_preload(true),
                    VK_ESCAPE | VK_F1 => self.answer_preload(false),
                    VK_LBUTTON => {
                        if let Some(p) = pointer(self.size()) {
                            self.pointer = Some(p);
                            match self.hits.iter().find(|h| h.holds(p)).map(|h| h.click) {
                                Some(Click::Yes) => self.answer_preload(true),
                                Some(Click::No) => self.answer_preload(false),
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
                self.changed = true;
                continue;
            }
            if open && self.asking {
                match vk {
                    VK_RETURN => self.click(Click::Yes),
                    VK_ESCAPE | VK_F1 => self.click(Click::No),
                    VK_LBUTTON => {
                        if let Some(p) = pointer(self.size()) {
                            self.pointer = Some(p);
                            if let Some(click) = self.hits.iter().find(|h| h.holds(p)).map(|h| h.click)
                                && matches!(click, Click::Yes | Click::No)
                            {
                                self.click(click);
                            }
                        }
                    }
                    _ => {}
                }
                self.changed = true;
                continue;
            }
            // Esc with something typed in the cheats' search empties it first.
            if open && vk == VK_ESCAPE && self.tab == CHEATS_TAB && crate::cheats::search_clear() {
                self.after_search();
                continue;
            }
            // Esc on a page of the Cheats tab goes back a page, not out of the menu.
            if open
                && vk == VK_ESCAPE
                && self.tab == CHEATS_TAB
                && self.capturing.is_none()
                && let Some(at) = crate::cheats::back()
            {
                self.at = at;
                self.note.clear();
                self.changed = true;
                continue;
            }
            // F4: the Cheats tab alone, at the right (again: closed). F1 over it: the whole menu.
            if vk == VK_F4 || (open && self.side && vk == VK_F1) {
                let side = vk == VK_F4 && !(open && self.side);
                crate::SETTINGS_MENU_OPEN.store(side || vk == VK_F1, Ordering::Relaxed);
                if side && self.tab != CHEATS_TAB {
                    self.go_tab(CHEATS_TAB);
                }
                self.side = side;
                self.last_side = side || vk == VK_F4;
                self.note.clear();
                self.changed = true;
                continue;
            }
            if vk == VK_F1 || (open && vk == VK_ESCAPE) {
                self.last_side = open && self.side;
                self.side = false;
                crate::SETTINGS_MENU_OPEN.store(!open && vk == VK_F1, Ordering::Relaxed);
                self.note.clear();
                self.changed = true;
                continue;
            }
            if !open {
                continue;
            }
            if vk == VK_LBUTTON {
                if let Some(p) = pointer(self.size()) {
                    self.pointer = Some(p);
                    if let Some(click) = self.hits.iter().find(|h| h.holds(p)).map(|h| h.click) {
                        self.click(click);
                    }
                }
                self.changed = true;
                continue;
            }
            self.key(vk);
            self.changed = true;
        }
        // The wheel moves the pick.
        let notches = crate::MENU_WHEEL.swap(0, Ordering::Relaxed);
        if Self::open() && notches != 0 && !self.asking && self.capturing.is_none() {
            let rows = rows_of(self.tab);
            for _ in 0..notches.unsigned_abs().min(10) {
                self.at = step_rows(&rows, self.at, if notches > 0 { -1 } else { 1 });
            }
            self.changed = true;
        }
        // The pointer: the row under it is the one picked.
        if Self::open() {
            let p = pointer(self.size());
            if p != self.pointer {
                self.pointer = p;
                if let Some(p) = p
                    && let Some(Click::Row(n)) = self.hits.iter().find(|h| h.holds(p)).map(|h| h.click)
                    && rows_of(self.tab).get(n).is_some_and(|r| r.pickable())
                {
                    self.at = n;
                }
                self.changed = true;
            }
        }
    }

    /// Asks once, a few seconds after the start, whether to translate every
    /// shader ahead, when that was neither done nor declined for these
    /// settings ([`crate::shader_cache::preload_marks`]), and the launcher is
    /// there to start the preload (`SIXMOON_MENU_PLAY`). Not on the warm-up
    /// start, which restarts by itself.
    fn maybe_ask_preload(&mut self) {
        static BEGAN: OnceLock<std::time::Instant> = OnceLock::new();
        if self.preload_asked || !self.recommend_asked || self.asking_recommend {
            return;
        }
        if BEGAN.get_or_init(std::time::Instant::now).elapsed() < Duration::from_secs(4) {
            return;
        }
        self.preload_asked = true;
        if get("SIXMOON_MENU_PLAY").is_empty() || get("SIXMOON_PRELOAD_ASK") == "0" {
            return;
        }
        let Some((done, declined)) = crate::shader_cache::preload_marks() else { return };
        // A mark that notes fewer pipelines than the title has shown since asks again.
        let now = known_pipelines_bytes();
        let noted = |mark: &std::path::Path| {
            std::fs::read_to_string(mark).ok().map(|t| crate::shader_cache::preload_mark_known(&t))
        };
        let marked = noted(&done).into_iter().chain(noted(&declined)).max();
        if let Some(then) = marked {
            if !crate::shader_cache::preload_outgrown(then, now) {
                return;
            }
            self.preload_again = true;
            tracing::info!(mark = %done.display(), then, now, "settings menu: the title showed many pipelines since the last preload; asking again");
        } else {
            tracing::info!(mark = %done.display(), "settings menu: the shaders were not preloaded with these settings; asking");
        }
        self.asking_preload = true;
        crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
        self.changed = true;
    }

    /// Shows the recommended settings once on a PC, a few seconds after the
    /// first start with the launcher (before the preload's question: the
    /// translations depend on the settings), not on the warm-up start.
    fn maybe_ask_recommend(&mut self) {
        static BEGAN: OnceLock<std::time::Instant> = OnceLock::new();
        if self.recommend_asked {
            return;
        }
        if BEGAN.get_or_init(std::time::Instant::now).elapsed() < Duration::from_secs(3) {
            return;
        }
        self.recommend_asked = true;
        if get("SIXMOON_MENU_PLAY").is_empty() || get("SIXMOON_RECOMMEND_ASK") == "0" {
            return;
        }
        if recommended_mark().is_none_or(|m| m.exists()) {
            return;
        }
        self.show_recommend();
    }

    /// Opens the menu on the recommended settings.
    fn show_recommend(&mut self) {
        let pc = Pc::read();
        tracing::info!(?pc, recommended = ?recommend(&pc), "settings menu: recommended settings shown");
        self.pc = Some(pc);
        self.asking_recommend = true;
        crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
        self.changed = true;
    }

    /// The answer to the recommended settings: yes sets and saves them (and
    /// restarts when one applies only then), no keeps what there is.
    fn answer_recommend(&mut self, yes: bool) {
        self.asking_recommend = false;
        if let Some(mark) = recommended_mark() {
            if let Some(dir) = mark.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&mark, "the recommended settings were offered on this PC\r\n");
        }
        let Some(pc) = self.pc.clone() else { return };
        if !yes {
            crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);
            return;
        }
        for (var, value) in recommend(&pc) {
            if let Some(i) = ITEMS.iter().position(|item| item.var == var) {
                self.values[i] = value.to_owned();
            }
        }
        // (The recommended settings are the balanced mode's.)
        if let Some(i) = ITEMS.iter().position(|item| item.var == PRESET) {
            self.values[i] = "balanced".to_owned();
        }
        note_mnk(&self.values);
        let needs_restart = ITEMS.iter().enumerate().any(|(i, item)| self.values[i] != self.at_start[i] && !live(item));
        if self.save() && needs_restart {
            self.restart(false);
        } else {
            crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);
        }
    }

    /// The answer to the question at the start: yes preloads (the game
    /// restarts through the launcher), no is remembered.
    fn answer_preload(&mut self, yes: bool) {
        self.asking_preload = false;
        if yes {
            if self.save() {
                self.restart(true);
            }
            return;
        }
        if let Some((_, declined)) = crate::shader_cache::preload_marks() {
            if let Some(dir) = declined.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let said = crate::shader_cache::preload_mark_text("the player said no to the preload with these settings", known_pipelines_bytes());
            let _ = std::fs::write(&declined, said);
        }
        crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);
    }

    /// A key pressed while the menu is shown.
    fn key(&mut self, vk: u16) {
        let rows = rows_of(self.tab);
        let total = rows.len().max(1);
        self.at = self.at.min(total - 1);
        match vk {
            VK_UP => self.at = step_rows(&rows, self.at, -1),
            VK_DOWN => self.at = step_rows(&rows, self.at, 1),
            // The cheats' search: a letter typed, one taken away; on its line, ◄ ► pick a pad's letter.
            VK_BACK if self.tab == CHEATS_TAB => {
                if crate::cheats::search_back() {
                    self.after_search();
                }
            }
            c if self.tab == CHEATS_TAB && self.searchable() && typed_char(c).is_some() => {
                if typed_char(c).is_some_and(crate::cheats::search_type) {
                    self.after_search();
                }
            }
            VK_LEFT | VK_RIGHT if matches!(rows[self.at], Row::Cheat(n) if cheat_entry(n) == Some(crate::cheats::Entry::Search)) => {
                crate::cheats::search_pick(if vk == VK_LEFT { -1 } else { 1 });
            }
            // F4's panel has the one tab.
            VK_TAB | VK_NEXT | VK_PRIOR if self.side => {}
            VK_TAB | VK_NEXT => self.go_tab(f1_tab_after(self.tab, 1)),
            VK_PRIOR => self.go_tab(f1_tab_after(self.tab, -1)),
            // In a long list of the Cheats tab, Left and Right turn its page.
            VK_LEFT | VK_RIGHT if matches!(rows[self.at], Row::Cheat(n) if cheat_entry(n).is_some_and(crate::cheats::in_list)) => {
                let by = if vk == VK_LEFT { -(CHEAT_LIST_PAGE as isize) } else { CHEAT_LIST_PAGE as isize };
                let first = rows.iter().position(|r| matches!(r, Row::Cheat(n) if cheat_entry(*n).is_some_and(crate::cheats::in_list))).unwrap_or(0);
                self.at = (self.at as isize + by).clamp(first as isize, total as isize - 1) as usize;
            }
            VK_LEFT => self.act(rows[self.at], -1),
            VK_RIGHT => self.act(rows[self.at], 1),
            VK_RETURN => self.enter(rows[self.at]),
            _ => {}
        }
    }

    /// Whether the Cheats page shown has a search (a page with a list).
    fn searchable(&self) -> bool {
        crate::cheats::entries(crate::cheats::page()).first() == Some(&crate::cheats::Entry::Search)
    }

    /// After the search changed: on its line still when it was picked, else on the first of the
    /// list it leaves.
    fn after_search(&mut self) {
        self.note.clear();
        if self.at == 0 {
            return;
        }
        let entries = crate::cheats::entries(crate::cheats::page());
        self.at = entries.iter().position(|e| crate::cheats::in_list(*e) || *e == crate::cheats::Entry::NoMatch).unwrap_or(0);
    }

    /// Enter, or a click, on a row: as Right, but a number of the Cheats tab is given as it is.
    fn enter(&mut self, row: Row) {
        match row {
            Row::Cheat(n) if cheat_entry(n) == Some(crate::cheats::Entry::Search) => {
                if crate::cheats::search_type_picked() {
                    self.after_search();
                }
            }
            Row::Cheat(n) => self.act_cheat(n, 1, true),
            _ => self.act(row, 1),
        }
    }

    /// Enter (`enter`), Left (-1) or Right (+1) on line `n` of the Cheats page shown.
    fn act_cheat(&mut self, n: usize, step: isize, enter: bool) {
        use crate::cheats::{Entry, Kind, ROWS};
        let Some(entry) = cheat_entry(n) else { return };
        let confirm = crate::cheats::CONFIRM.get(lang_index(lang()));
        let confirmed = self.note == confirm;
        self.note.clear();
        match entry {
            Entry::Row(i) if ROWS[i].id == "enable" && step > 0 => {
                if confirmed {
                    crate::cheats::enable();
                    self.at = 0;
                } else {
                    self.note = confirm.to_owned();
                }
            }
            Entry::Row(i) if ROWS[i].id == "enable" => {}
            Entry::Row(i) => match ROWS[i].kind {
                Kind::Go(page) if step > 0 => {
                    crate::cheats::open(page, n);
                    let rows = rows_of(self.tab);
                    self.at = if rows.first().is_some_and(|r| r.pickable()) { 0 } else { step_rows(&rows, 0, 1) };
                }
                Kind::Go(_) => {}
                _ => {
                    crate::cheats::press(i, step, enter);
                }
            },
            _ if step > 0 => {
                crate::cheats::press_entry(entry);
            }
            _ => {}
        }
    }

    fn go_tab(&mut self, tab: usize) {
        if tab == CHEATS_TAB {
            crate::cheats::home_page();
        }
        self.tab = tab;
        let rows = rows_of(tab);
        self.at = if rows.first().is_some_and(|r| r.pickable()) { 0 } else { step_rows(&rows, 0, 1) };
        self.note.clear();
    }

    /// A click on a part of the menu.
    fn click(&mut self, click: Click) {
        let rows = rows_of(self.tab);
        match click {
            Click::Tab(t) => self.go_tab(t),
            Click::Row(n) => {
                if let Some(row) = rows.get(n).copied().filter(|r| r.pickable()) {
                    self.at = n;
                    self.enter(row);
                }
            }
            Click::Less(n) | Click::More(n) => {
                if let Some(row) = rows.get(n).copied() {
                    self.at = n;
                    self.act(row, if matches!(click, Click::Less(_)) { -1 } else { 1 });
                }
            }
            Click::Save => self.save_and_ask(),
            Click::Yes => {
                self.asking = false;
                if self.save() {
                    self.restart(false);
                }
            }
            Click::No => self.asking = false,
        }
    }

    /// Binds `key` to `action` first in `bindings.ini` (its other keys stay after it), and has
    /// the input module read the file again: at once.
    fn bind(&mut self, action: usize, key: u8) {
        let Some(path) = bindings_file() else {
            self.note = T.no_bindings.get(lang()).to_owned();
            return;
        };
        let name = ACTIONS[action].0;
        let written = key_written(key);
        let mut keys = vec![written.clone()];
        keys.extend(bound_keys(action).into_iter().skip(1).filter(|k| !k.eq_ignore_ascii_case(&written)));
        let line = format!("{name} = {}", keys.join(", "));
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let mut found = false;
        let mut out: Vec<String> = text
            .lines()
            .map(|l| {
                let body = l.split('#').next().unwrap_or("");
                match body.split_once('=') {
                    Some((k, _)) if k.trim().eq_ignore_ascii_case(name) && !found => {
                        found = true;
                        line.clone()
                    }
                    _ => l.to_owned(),
                }
            })
            .collect();
        if !found {
            out.push(line);
        }
        match std::fs::write(&path, out.join("\r\n") + "\r\n") {
            Ok(()) => {
                crate::MNK_BINDINGS_CHANGED.fetch_add(1, Ordering::Relaxed);
                self.note = T.key_changed.get(lang()).to_owned();
            }
            Err(_) => self.note = T.no_bindings.get(lang()).to_owned(),
        }
    }

    /// Saves, and asks whether to restart now when a change applies only then.
    fn save_and_ask(&mut self) {
        let needs_restart = ITEMS.iter().enumerate().any(|(i, item)| self.values[i] != self.at_start[i] && !live(item));
        if self.save() && needs_restart {
            self.asking = true;
        }
    }

    /// Enter, Left (-1) or Right (+1) on a row: a setting changes, an action runs.
    fn act(&mut self, row: Row, step: isize) {
        // Only an Enter right after the first one starts a preload.
        let confirmed = self.note == T.confirm_preload.get(lang());
        let quit_confirmed = self.note == T.confirm_quit.get(lang());
        let import_confirmed = self.note.starts_with(T.confirm_import.get(lang()));
        if confirmed || quit_confirmed || import_confirmed {
            self.note.clear();
        }
        match row {
            Row::Item(i) => self.change_and_save(i, step),
            Row::Key(section, k) if step > 0 => {
                if let Some(action) = CONTROLS[section].1[k].action {
                    self.capturing = Some(action);
                    self.note.clear();
                    CAPTURE.store(true, Ordering::Relaxed);
                }
            }
            Row::Cheat(n) => self.act_cheat(n, step, false),
            Row::Action(a) if step > 0 => match a {
                0 => self.save_and_ask(),
                PRELOAD if !confirmed => self.note = T.confirm_preload.get(lang()).to_owned(),
                PRELOAD => {
                    if self.save() {
                        self.restart(true);
                    }
                }
                2 => self.show_recommend(),
                3 => self.reset(),
                EXPORT => {
                    self.note = match super::saves::export() {
                        Ok(to) => format!("{} {}", T.exported.get(lang()), to.display()),
                        Err(e) => format!("{} {e}", T.save_failed.get(lang())),
                    }
                }
                IMPORT => {
                    self.note = match super::saves::newest() {
                        None => T.no_import.get(lang()).to_owned(),
                        Some(from) if !import_confirmed => format!(
                            "{} {}",
                            T.confirm_import.get(lang()),
                            from.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                        ),
                        Some(from) => match super::saves::queue_import(&from) {
                            Ok(()) => T.import_queued.get(lang()).to_owned(),
                            Err(e) => format!("{} {e}", T.save_failed.get(lang())),
                        },
                    }
                }
                QUIT if !quit_confirmed => self.note = T.confirm_quit.get(lang()).to_owned(),
                QUIT => self.quit(),
                _ => crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed),
            },
            _ => {}
        }
    }

    /// Paints the menu on `canvas` (the whole picture) and notes its clickable parts.
    fn paint(&mut self, canvas: &mut Canvas) {
        if self.side && !self.asking && !self.asking_preload && !self.asking_recommend {
            self.paint_side(canvas);
            return;
        }
        let lang = lang();
        let mut hits = Vec::new();
        let (w, h) = (canvas.w as i32, canvas.h as i32);
        let s = |v: f32| (v * h as f32 / 1080.0).round() as i32;
        canvas.clear();
        canvas.rect(0, 0, w, h, PANEL);
        canvas.rect(0, 0, w, s(130.0), PANEL_DARK);
        let heading = |size: f32, colour: Rgba, align: Align| Style { face: Face::Heading, size: s(size) as u32, colour, align, upper: true };
        let body = |size: f32, colour: Rgba| Style { face: Face::Body, size: s(size) as u32, colour, align: Align::Left, upper: false };
        let light = |size: f32, colour: Rgba| Style { face: Face::Light, size: s(size) as u32, colour, align: Align::Left, upper: false };
        let left = s(60.0);
        let over = |hit: &Hit| self.pointer.is_some_and(|p| hit.holds(p));
        // Title and tabs.
        canvas.text(T.title.get(lang), left, s(22.0), heading(40.0, WHITE, Align::Left));
        let mut x = left;
        let tab_y = s(78.0);
        let tab_h = s(46.0);
        for (t, name) in T.tabs.iter().enumerate().filter(|(t, _)| F1_TABS.contains(t)) {
            let text = name.get(lang).to_uppercase();
            let (tw, _) = Canvas::measure(&text, heading(26.0, WHITE, Align::Left));
            let box_w = tw + s(44.0);
            let hit = Hit { x, y: tab_y, w: box_w, h: tab_h, click: Click::Tab(t) };
            let active = t == self.tab;
            let fill = if active { WHITE } else if over(&hit) { TAB_OVER } else { TAB_OFF };
            canvas.rect(x, tab_y, box_w, tab_h, fill);
            canvas.text(&text, x + s(22.0), tab_y + s(7.0), heading(26.0, if active { INK } else { WHITE }, Align::Left));
            hits.push(hit);
            x += box_w + s(8.0);
        }
        // Rows.
        let rows = rows_of(self.tab);
        let achievements = if self.tab == ACHIEVEMENTS_TAB { crate::achieve::all() } else { Vec::new() };
        let cheat_entries = if self.tab == CHEATS_TAB { crate::cheats::entries(crate::cheats::page()) } else { Vec::new() };
        // Where in the Cheats tab: its pages from the first to the one shown.
        if self.tab == CHEATS_TAB {
            let path: Vec<&str> = crate::cheats::path().iter().map(|p| p.title().get(lang_index(lang))).collect();
            canvas.text(&path.join("  ›  "), w - s(60.0), s(30.0), heading(26.0, PINK, Align::Right));
        }
        let row_h = s(54.0);
        let list_w = (w as f32 * 0.58) as i32;
        let value_x = left + (list_w as f32 * 0.62) as i32;
        let mut y = s(160.0);
        let max_rows = ((h - s(160.0) - s(300.0)) / row_h).max(1) as usize;
        self.top = shown_from(self.top, self.at, rows.len(), max_rows);
        let first = self.top;
        for (n, row) in rows.iter().enumerate().skip(first).take(max_rows) {
            let picked = n == self.at;
            let hit = Hit { x: left - s(16.0), y, w: list_w, h: row_h, click: Click::Row(n) };
            if picked {
                canvas.fade_rect(left - s(16.0), y, list_w, row_h, BAR);
            } else if row.pickable() && over(&hit) {
                canvas.fade_rect(left - s(16.0), y, list_w, row_h, Rgba(255, 255, 255, 40));
            }
            let ink = if picked { INK } else { WHITE };
            match *row {
                Row::Item(i) => {
                    let item = &ITEMS[i];
                    canvas.text(item.label.get(lang), left, y + s(12.0), body(26.0, ink));
                    let value = shown_value(item, &self.values[i], lang);
                    canvas.text("‹", value_x, y + s(10.0), body(28.0, ink));
                    canvas.text(&value, value_x + s(26.0), y + s(12.0), body(26.0, ink));
                    let (vw, _) = Canvas::measure(&value, body(26.0, ink));
                    canvas.text("›", value_x + s(34.0) + vw, y + s(10.0), body(28.0, ink));
                    hits.push(Hit { x: value_x - s(10.0), y, w: s(30.0), h: row_h, click: Click::Less(n) });
                    hits.push(Hit { x: value_x + s(26.0) + vw, y, w: s(30.0), h: row_h, click: Click::More(n) });
                    let mut mark = String::new();
                    if self.values[i] != self.started[i] {
                        mark.push('*');
                    }
                    // Saved, but this run still has what it started with (a change of a
                    // setting that is not live needs a restart).
                    if self.waits_for_restart(i) {
                        if !mark.is_empty() {
                            mark.push(' ');
                        }
                        mark.push_str(T.after_restart.get(lang));
                    }
                    if live(item) {
                        if !mark.is_empty() {
                            mark.push(' ');
                        }
                        mark.push_str(T.live.get(lang));
                    }
                    if !mark.is_empty() {
                        canvas.text(&mark, left + list_w - s(36.0), y + s(16.0), Style { face: Face::Light, size: s(18.0) as u32, colour: PINK, align: Align::Right, upper: true });
                    }
                }
                Row::Action(a) => {
                    canvas.text(T.actions[a].get(lang), left, y + s(11.0), heading(26.0, ink, Align::Left));
                }
                Row::Head(section) => {
                    canvas.text(CONTROLS[section].0.get(lang), left, y + s(18.0), Style { face: Face::Heading, size: s(22.0) as u32, colour: PINK, align: Align::Left, upper: true });
                    canvas.hline(left, y + row_h - s(6.0), list_w - s(40.0), Rgba(255, 255, 255, 50));
                }
                Row::Key(section, k) => {
                    let key = &CONTROLS[section].1[k];
                    let capturing = key.action.is_some() && key.action == self.capturing;
                    let name = match key.action {
                        Some(_) if capturing => T.press_key.get(lang).to_owned(),
                        Some(action) => key_name(bound(action), lang),
                        None => key.key.to_owned(),
                    };
                    let cap = Style { face: Face::Heading, size: s(22.0) as u32, colour: INK, align: Align::Center, upper: true };
                    let kw = Canvas::measure(&name, cap).0 + s(24.0);
                    let fill = if capturing { PINK } else if picked { INK } else { KEYCAP };
                    canvas.rect(left, y + s(8.0), kw, s(38.0), fill);
                    canvas.text(&name, left + kw / 2, y + s(15.0), Style { colour: if picked || capturing { WHITE } else { INK }, ..cap });
                    canvas.text(key.what.get(lang), left + s(260.0).max(kw + s(20.0)), y + s(12.0), body(26.0, ink));
                }
                Row::Cheat(c) => {
                    if let Some(entry) = cheat_entries.get(c).copied() {
                        let li = lang_index(lang);
                        canvas.text(&crate::cheats::name(entry, li), left, y + s(12.0), body(26.0, ink));
                        let (state, on) = crate::cheats::shown_value(entry, li);
                        let quiet = matches!(entry, crate::cheats::Entry::Row(i) if crate::cheats::ROWS[i].kind == crate::cheats::Kind::Toggle);
                        let colour = if picked { INK } else if on { GOLD } else if quiet { DIM } else { PINK };
                        canvas.text(&state, left + list_w - s(36.0), y + s(14.0), Style { face: Face::Heading, size: s(22.0) as u32, colour, align: Align::Right, upper: true });
                    }
                }
                Row::Achievement(n) => {
                    if let Some((entry, at)) = achievements.get(n) {
                        let colour = if picked { INK } else if at.is_some() { GOLD } else { DIM };
                        // Its picture when this PC has it (in grey until reached), else a star.
                        if let Some(icon) = crate::achieve::icon(entry.id) {
                            canvas.image(left, y + s(5.0), s(44.0), (icon.w, icon.h, &icon.rgba), at.is_none());
                        } else {
                            let mark = if at.is_some() { "★" } else { "☆" };
                            canvas.text(mark, left + s(6.0), y + s(10.0), body(28.0, colour));
                        }
                        canvas.text(&entry.name, left + s(56.0), y + s(12.0), body(26.0, if picked { INK } else if at.is_some() { WHITE } else { DIM }));
                        let points = T.achievement_points.get(lang).replace("{n}", &entry.points.to_string());
                        canvas.text(&points, left + list_w - s(36.0), y + s(14.0), Style { face: Face::Heading, size: s(22.0) as u32, colour, align: Align::Right, upper: true });
                    }
                }
            }
            hits.push(hit);
            y += row_h;
        }
        // More rows above or below the window shown.
        if first > 0 {
            canvas.text("▲", left + list_w - s(40.0), s(136.0), Style { face: Face::Heading, size: s(20.0) as u32, colour: DIM, align: Align::Right, upper: true });
        }
        if first + max_rows < rows.len() {
            canvas.text(&format!("▼ {}", T.more.get(lang)), left + list_w - s(40.0), y + s(2.0), Style { face: Face::Heading, size: s(20.0) as u32, colour: PINK, align: Align::Right, upper: true });
        }
        // The explanation of the row picked, wrapped.
        let about_owned: String;
        let about = match rows.get(self.at) {
            Some(Row::Item(i)) if self.waits_for_restart(*i) => {
                let now = shown_value(&ITEMS[*i], &self.at_start[*i], lang);
                about_owned = format!("{} {}", ITEMS[*i].about.get(lang), T.running_now.get(lang).replace("{v}", &now));
                &about_owned
            }
            Some(Row::Item(i)) => ITEMS[*i].about.get(lang),
            Some(Row::Action(a)) => T.about_actions[*a].get(lang),
            Some(Row::Key(section, k)) => if CONTROLS[*section].1[*k].action.is_some() { T.about_bind.get(lang) } else { T.about_key.get(lang) },
            Some(Row::Head(_)) => T.about_head.get(lang),
            Some(Row::Achievement(n)) => {
                about_owned = match locked_text(lang) {
                    Some(locked) => format!("{} {locked}", achievement_about(achievements.get(*n), lang)),
                    None => achievement_about(achievements.get(*n), lang),
                };
                &about_owned
            }
            Some(Row::Cheat(c)) => {
                let li = lang_index(lang);
                about_owned = match cheat_entries.get(*c).copied() {
                    Some(e @ crate::cheats::Entry::Row(i)) if crate::cheats::ROWS[i].id == "enable" => crate::cheats::about(e, li),
                Some(e @ (crate::cheats::Entry::Search | crate::cheats::Entry::NoMatch)) => crate::cheats::about(e, li),
                    Some(e) => format!("{} {}", crate::cheats::about(e, li), locked_text(lang).unwrap_or_else(|| crate::cheats::WARNING.get(li).to_owned())),
                    None => String::new(),
                };
                &about_owned
            }
            None if self.tab == ACHIEVEMENTS_TAB => T.achievements_none.get(lang),
            None => "",
        };
        let about_y = h - s(290.0);
        canvas.hline(left, about_y - s(12.0), list_w, Rgba(255, 255, 255, 60));
        let style = light(22.0, DIM);
        let mut yy = about_y;
        for line in Canvas::wrap(about, list_w - s(20.0), style) {
            canvas.text(&line, left, yy, style);
            yy += s(28.0);
        }
        // The note, the key prompts, the buttons and the credit.
        let cheat_note = if self.tab == CHEATS_TAB && self.note.is_empty() { crate::cheats::note_line(lang_index(lang)) } else { None };
        let note = match &cheat_note {
            Some(n) => n.clone(),
            None if self.note.is_empty() => T.changed.get(lang).to_owned(),
            None => self.note.clone(),
        };
        canvas.text(&note, left, h - s(150.0), light(20.0, if self.note.is_empty() && cheat_note.is_none() { DIM } else { PINK }));
        let mut px = left;
        let py = h - s(92.0);
        for (what, key) in [(T.help_pick.get(lang), "▲▼"), (T.help_change.get(lang), "◄ ►"), (T.help_tab.get(lang), "TAB"), (T.help_back.get(lang), "ESC"), (T.help_click.get(lang), "🖱")] {
            let (tw, _) = canvas.text(what, px, py + s(6.0), heading(28.0, WHITE, Align::Left));
            px += tw + s(14.0);
            let kw = Canvas::measure(key, heading(22.0, INK, Align::Center)).0 + s(24.0);
            canvas.rect(px, py + s(2.0), kw, s(38.0), KEYCAP);
            canvas.text(key, px + kw / 2, py + s(9.0), Style { face: Face::Heading, size: s(22.0) as u32, colour: INK, align: Align::Center, upper: true });
            px += kw + s(40.0);
        }
        // The buttons, from the right.
        let mut bx = w - s(60.0);
        {
            let (text, click) = (T.save_button.get(lang), Click::Save);
            let style = heading(26.0, INK, Align::Center);
            let bw = Canvas::measure(text, style).0 + s(48.0);
            bx -= bw;
            let hit = Hit { x: bx, y: py - s(4.0), w: bw, h: s(50.0), click };
            canvas.rect(bx, py - s(4.0), bw, s(50.0), if over(&hit) { PINK } else { KEYCAP });
            canvas.text(text, bx + bw / 2, py + s(7.0), Style { colour: if over(&hit) { WHITE } else { INK }, ..style });
            hits.push(hit);
        }
        canvas.text(REPO, w - s(40.0), h - s(40.0), Style { face: Face::Light, size: s(17.0) as u32, colour: DIM, align: Align::Right, upper: false });
        // The recommended settings.
        if self.asking_recommend {
            let pc = self.pc.clone().unwrap_or_default();
            let rec = recommend(&pc);
            canvas.rect(0, 0, w, h, Rgba(10, 6, 16, 210));
            let box_w = s(1200.0);
            let low_ram = pc.ram_mb > 0 && pc.ram_mb < 31 * 1024;
            let box_h = s(if low_ram { 860.0 } else { 800.0 });
            let (bx, by) = ((w - box_w) / 2, (h - box_h) / 2);
            canvas.rect(bx, by, box_w, box_h, PANEL_DARK);
            canvas.rect(bx, by, box_w, s(6.0), PINK);
            canvas.text(T.rec_title.get(lang), bx + s(40.0), by + s(30.0), heading(36.0, WHITE, Align::Left));
            let mut yy = by + s(96.0);
            canvas.text(T.rec_found.get(lang), bx + s(40.0), yy, Style { face: Face::Heading, size: s(22.0) as u32, colour: PINK, align: Align::Left, upper: true });
            yy += s(36.0);
            let gb = |mb: u64| format!("{:.0} GB", mb as f64 / 1024.0);
            let found = [
                (T.rec_cpu.get(lang), if pc.threads > 0 { format!("{} ({} threads)", pc.cpu, pc.threads) } else { pc.cpu.clone() }),
                (T.rec_ram.get(lang), gb(pc.ram_mb)),
                (T.rec_gpu.get(lang), format!("{} ({})", pc.gpu, gb(pc.vram_mb))),
            ];
            for (what, value) in found {
                canvas.text(what, bx + s(40.0), yy, body(24.0, DIM));
                canvas.text(&value, bx + s(320.0), yy, body(24.0, WHITE));
                yy += s(34.0);
            }
            yy += s(16.0);
            canvas.text(T.rec_will.get(lang), bx + s(40.0), yy, Style { face: Face::Heading, size: s(22.0) as u32, colour: PINK, align: Align::Left, upper: true });
            yy += s(36.0);
            for (var, value) in &rec {
                let Some(i) = ITEMS.iter().position(|item| item.var == *var) else { continue };
                let item = &ITEMS[i];
                let changes = self.values[i] != *value;
                canvas.text(item.label.get(lang), bx + s(40.0), yy, body(24.0, DIM));
                let shown = shown_value(item, value, lang);
                canvas.text(&shown, bx + s(560.0), yy, body(24.0, if changes { WHITE } else { DIM }));
                if changes {
                    let now = shown_value(item, &self.values[i], lang);
                    canvas.text(&format!("({now})"), bx + box_w - s(40.0), yy + s(2.0), Style { face: Face::Light, size: s(20.0) as u32, colour: DIM, align: Align::Right, upper: false });
                }
                yy += s(32.0);
            }
            if low_ram {
                yy += s(10.0);
                let style = body(22.0, PINK);
                for line in Canvas::wrap(T.rec_low_ram.get(lang), box_w - s(80.0), style) {
                    canvas.text(&line, bx + s(40.0), yy, style);
                    yy += s(30.0);
                }
            }
            canvas.text(T.rec_apply.get(lang), bx + s(40.0), by + box_h - s(120.0), body(24.0, WHITE));
            let mut x = bx + box_w - s(40.0);
            hits.clear();
            for (text, click) in [(T.no.get(lang), Click::No), (T.yes.get(lang), Click::Yes)] {
                let cap = heading(26.0, INK, Align::Center);
                let bw = Canvas::measure(text, cap).0 + s(60.0);
                x -= bw;
                let hit = Hit { x, y: by + box_h - s(80.0), w: bw, h: s(50.0), click };
                let primary = click == Click::Yes;
                canvas.rect(hit.x, hit.y, bw, s(50.0), if over(&hit) { PINK } else if primary { KEYCAP } else { TAB_OVER });
                canvas.text(text, x + bw / 2, hit.y + s(11.0), Style { colour: if over(&hit) || !primary { WHITE } else { INK }, ..cap });
                hits.push(hit);
                x -= s(16.0);
            }
            canvas.text(&format!("ENTER = {}   ESC = {}", T.yes.get(lang), T.no.get(lang)), bx + s(40.0), by + box_h - s(66.0), light(20.0, DIM));
        }
        // The question at the start: preload the shaders?
        if self.asking_preload {
            canvas.rect(0, 0, w, h, Rgba(10, 6, 16, 200));
            let box_w = s(1100.0);
            let box_h = s(420.0);
            let (bx, by) = ((w - box_w) / 2, (h - box_h) / 2);
            canvas.rect(bx, by, box_w, box_h, PANEL_DARK);
            canvas.rect(bx, by, box_w, s(6.0), PINK);
            canvas.text(T.preload_title.get(lang), bx + s(40.0), by + s(30.0), heading(36.0, WHITE, Align::Left));
            let style = body(24.0, DIM);
            let mut yy = by + s(92.0);
            let ask = if self.preload_again { T.preload_again.get(lang) } else { T.preload_ask.get(lang) };
            for line in Canvas::wrap(ask, box_w - s(80.0), style) {
                canvas.text(&line, bx + s(40.0), yy, style);
                yy += s(32.0);
            }
            let mut x = bx + box_w - s(40.0);
            hits.clear();
            for (text, click) in [(T.no.get(lang), Click::No), (T.yes.get(lang), Click::Yes)] {
                let cap = heading(26.0, INK, Align::Center);
                let bw = Canvas::measure(text, cap).0 + s(60.0);
                x -= bw;
                let hit = Hit { x, y: by + box_h - s(80.0), w: bw, h: s(50.0), click };
                let primary = click == Click::Yes;
                canvas.rect(hit.x, hit.y, bw, s(50.0), if over(&hit) { PINK } else if primary { KEYCAP } else { TAB_OVER });
                canvas.text(text, x + bw / 2, hit.y + s(11.0), Style { colour: if over(&hit) || !primary { WHITE } else { INK }, ..cap });
                hits.push(hit);
                x -= s(16.0);
            }
            canvas.text(&format!("ENTER = {}   ESC = {}", T.yes.get(lang), T.no.get(lang)), bx + s(40.0), by + box_h - s(66.0), light(20.0, DIM));
        }
        // The question: restart now?
        if self.asking {
            canvas.rect(0, 0, w, h, Rgba(10, 6, 16, 150));
            let box_w = s(900.0);
            let box_h = s(260.0);
            let (bx, by) = ((w - box_w) / 2, (h - box_h) / 2);
            canvas.rect(bx, by, box_w, box_h, PANEL_DARK);
            canvas.rect(bx, by, box_w, s(6.0), PINK);
            let style = body(26.0, WHITE);
            let mut yy = by + s(40.0);
            for line in Canvas::wrap(T.restart_ask.get(lang), box_w - s(80.0), style) {
                canvas.text(&line, bx + s(40.0), yy, style);
                yy += s(34.0);
            }
            let mut x = bx + box_w - s(40.0);
            // Only these two take a click while the question is up.
            hits.clear();
            for (text, click) in [(T.no.get(lang), Click::No), (T.yes.get(lang), Click::Yes)] {
                let cap = heading(26.0, INK, Align::Center);
                let bw = Canvas::measure(text, cap).0 + s(60.0);
                x -= bw;
                let hit = Hit { x, y: by + box_h - s(80.0), w: bw, h: s(50.0), click };
                let primary = click == Click::Yes;
                canvas.rect(hit.x, hit.y, bw, s(50.0), if over(&hit) { PINK } else if primary { KEYCAP } else { TAB_OVER });
                canvas.text(text, x + bw / 2, hit.y + s(11.0), Style { colour: if over(&hit) || !primary { WHITE } else { INK }, ..cap });
                hits.push(hit);
                x -= s(16.0);
            }
            canvas.text(&format!("ENTER = {}   ESC = {}", T.yes.get(lang), T.no.get(lang)), bx + s(40.0), by + box_h - s(66.0), light(20.0, DIM));
        }
        // The pointer, when the system's is hidden.
        if let Some((px, py)) = self.pointer
            && pointer_hidden()
        {
            canvas.cursor(px, py, (h / 720).max(1));
        }
        self.hits = hits;
    }

    /// F4's panel: the Cheats tab alone, in a column at the right of the picture, the rest of the
    /// picture left clear so the game is seen beside it.
    fn paint_side(&mut self, canvas: &mut Canvas) {
        let lang = lang();
        let li = lang_index(lang);
        let mut hits = Vec::new();
        let (w, h) = (canvas.w as i32, canvas.h as i32);
        let s = |v: f32| (v * h as f32 / 1080.0).round() as i32;
        let heading = |size: f32, colour: Rgba, align: Align| Style { face: Face::Heading, size: s(size) as u32, colour, align, upper: true };
        let body = |size: f32, colour: Rgba| Style { face: Face::Body, size: s(size) as u32, colour, align: Align::Left, upper: false };
        let light = |size: f32, colour: Rgba| Style { face: Face::Light, size: s(size) as u32, colour, align: Align::Left, upper: false };
        let over = |hit: &Hit| self.pointer.is_some_and(|p| hit.holds(p));
        canvas.clear();
        let pw = s(600.0).min(w / 2);
        let (px, py) = (w - pw - s(32.0), s(60.0));
        let ph = h - py - s(60.0);
        let pad = s(24.0);
        let inner = pw - 2 * pad;
        canvas.rect(px, py, pw, ph, PANEL);
        canvas.rect(px, py, pw, s(96.0), PANEL_DARK);
        canvas.rect(px, py, pw, s(5.0), PINK);
        canvas.text(T.tabs[CHEATS_TAB].get(lang), px + pad, py + s(16.0), heading(32.0, WHITE, Align::Left));
        canvas.text("F4", px + pw - pad, py + s(22.0), heading(22.0, DIM, Align::Right));
        // Where: its pages from the first to the one shown (the end of it, when long).
        let path: Vec<&str> = crate::cheats::path().iter().map(|p| p.title().get(li)).collect();
        let path_style = heading(20.0, PINK, Align::Left);
        let path = Canvas::wrap(&path.join("  ›  "), inner, path_style).pop().unwrap_or_default();
        canvas.text(&path, px + pad, py + s(60.0), path_style);
        // Rows.
        let rows = rows_of(self.tab);
        let entries = crate::cheats::entries(crate::cheats::page());
        let row_h = s(42.0);
        let top = py + s(112.0);
        let about_h = s(280.0);
        let max_rows = ((ph - s(112.0) - about_h) / row_h).max(1) as usize;
        self.top = shown_from(self.top, self.at, rows.len(), max_rows);
        let first = self.top;
        let mut y = top;
        for (n, row) in rows.iter().enumerate().skip(first).take(max_rows) {
            let picked = n == self.at;
            let hit = Hit { x: px + s(8.0), y, w: pw - s(16.0), h: row_h, click: Click::Row(n) };
            if picked {
                canvas.fade_rect(hit.x, y, hit.w, row_h, BAR);
            } else if row.pickable() && over(&hit) {
                canvas.fade_rect(hit.x, y, hit.w, row_h, Rgba(255, 255, 255, 40));
            }
            if let Row::Cheat(c) = *row
                && let Some(entry) = entries.get(c).copied()
            {
                let (state, on) = crate::cheats::shown_value(entry, li);
                let quiet = matches!(entry, crate::cheats::Entry::Row(i) if crate::cheats::ROWS[i].kind == crate::cheats::Kind::Toggle);
                let colour = if picked { INK } else if on { GOLD } else if quiet { DIM } else { PINK };
                let state_style = Style { face: Face::Heading, size: s(19.0) as u32, colour, align: Align::Right, upper: true };
                let (sw, _) = Canvas::measure(&state, state_style);
                let name_style = body(22.0, if picked { INK } else { WHITE });
                let name = Canvas::wrap(&crate::cheats::name(entry, li), inner - sw - s(16.0), name_style).into_iter().next().unwrap_or_default();
                canvas.text(&name, px + pad, y + s(9.0), name_style);
                canvas.text(&state, px + pw - pad, y + s(11.0), state_style);
            }
            hits.push(hit);
            y += row_h;
        }
        if first > 0 {
            canvas.text("▲", px + pw - pad, top - s(18.0), heading(16.0, DIM, Align::Right));
        }
        if first + max_rows < rows.len() {
            canvas.text(&format!("▼ {}", T.more.get(lang)), px + pw - pad, y + s(2.0), heading(16.0, PINK, Align::Right));
        }
        // The row picked, explained (as F1 explains it); the note; the keys.
        let about_y = py + ph - about_h + s(24.0);
        canvas.hline(px + pad, about_y - s(10.0), inner, Rgba(255, 255, 255, 60));
        let about = match rows.get(self.at) {
            Some(Row::Cheat(c)) => match entries.get(*c).copied() {
                Some(e @ crate::cheats::Entry::Row(i)) if crate::cheats::ROWS[i].id == "enable" => crate::cheats::about(e, li),
                Some(e @ (crate::cheats::Entry::Search | crate::cheats::Entry::NoMatch)) => crate::cheats::about(e, li),
                Some(e) => format!("{} {}", crate::cheats::about(e, li), locked_text(lang).unwrap_or_else(|| crate::cheats::WARNING.get(li).to_owned())),
                None => String::new(),
            },
            _ => String::new(),
        };
        let style = light(19.0, DIM);
        let mut yy = about_y;
        for line in Canvas::wrap(&about, inner, style).into_iter().take(4) {
            canvas.text(&line, px + pad, yy, style);
            yy += s(24.0);
        }
        let note = if self.note.is_empty() { crate::cheats::note_line(li) } else { Some(self.note.clone()) };
        if let Some(note) = note {
            let style = light(18.0, PINK);
            let mut yy = py + ph - s(124.0);
            for line in Canvas::wrap(&note, inner, style).into_iter().take(2) {
                canvas.text(&line, px + pad, yy, style);
                yy += s(22.0);
            }
        }
        let keys = L3(
            "▲▼ escolher   ◄► mudar   ENTER ok   ESC voltar   F4 fechar   F1 menu",
            "▲▼ pick   ◄► change   ENTER ok   ESC back   F4 close   F1 menu",
            "▲▼ elegir   ◄► cambiar   ENTER ok   ESC volver   F4 cerrar   F1 menú",
        );
        let pad_keys = L3(
            "Controle: A ok   B voltar/fechar   Y menu   X apaga letra",
            "Pad: A ok   B back/close   Y menu   X delete a letter",
            "Mando: A ok   B volver/cerrar   Y menú   X borra letra",
        );
        let style = heading(17.0, WHITE, Align::Left);
        if let Some(line) = Canvas::wrap(keys.get(lang), inner, style).first() {
            canvas.text(line, px + pad, py + ph - s(72.0), style);
        }
        if let Some(line) = Canvas::wrap(pad_keys.get(lang), inner, style).first() {
            canvas.text(line, px + pad, py + ph - s(44.0), Style { colour: DIM, ..style });
        }
        // The pointer, when the system's is hidden.
        if let Some((cx, cy)) = self.pointer
            && pointer_hidden()
        {
            canvas.cursor(cx, cy, (h / 720).max(1));
        }
        self.hits = hits;
    }

    /// Records the draw of the menu (or the frame-rate line) over `back` (in
    /// the copy-destination state, left so).
    pub(super) fn draw(&mut self, host: &Host, list: &HostList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
        if self.failed || width == 0 || height == 0 {
            return;
        }
        let open = Self::open();
        let line = if open { None } else { fps_line() };
        // The menu draws its own pointer while shown (the system's is hidden with the mouse captured).
        // (No pointer outside the menu: with mouse look the cursor sits in the middle.)
        let cursor: Option<(i32, i32)> = None;
        // The start's notice, for its first seconds on the picture (not over the menu).
        let since = *self.notice_since.get_or_insert_with(std::time::Instant::now);
        let notice_on = !self.notice.is_empty() && !open && since.elapsed() < NOTICE_FOR;
        // A clear problem (`crate::alert`), after the start's notice and never over the menu.
        crate::alert::poll(|| host.card_memory());
        if self.alert.is_some_and(|(_, at)| at.elapsed() >= crate::alert::SHOWN_FOR) {
            self.alert = None;
        }
        if self.alert.is_none() && !open && !notice_on && let Some(kind) = crate::alert::take() {
            self.alert = Some((kind, std::time::Instant::now()));
        }
        let alert_on = self.alert.filter(|_| !open);
        // An achievement reached (`crate::achieve`): its card for a few seconds, not over the menu.
        crate::achieve::test_poll();
        if self.toast.as_ref().is_some_and(|(t, at)| at.elapsed() >= Duration::from_secs(if t.entry.platinum { 12 } else { 8 })) {
            self.toast = None;
        }
        if self.toast.is_none() && !open && let Some(t) = crate::achieve::take_toast() {
            self.toast = Some((t, std::time::Instant::now()));
        }
        let toast_on = self.toast.clone().filter(|_| !open).map(|(t, _)| t);
        if self.toast_painted != toast_on.is_some() {
            self.toast_painted = toast_on.is_some();
            self.changed = true;
        }
        if !open && line.is_none() && cursor.is_none() && !notice_on && alert_on.is_none() && toast_on.is_none() {
            if self.alert_painted {
                self.alert_painted = false;
                self.changed = true;
            }
            if self.notice_painted {
                // (Gone: the next paint is the menu's or the line's, which clears it.)
                self.notice_painted = false;
                self.changed = true;
            }
            return;
        }
        // Our own draws are not part of a recorded frame (the recorder is in diagnostics builds).
        #[cfg(feature = "diagnostics")]
        let _ours = crate::replay::record::unrecorded();
        if self.overlay.as_ref().is_none_or(|o| !o.fits(format, width, height)) {
            std::mem::forget(self.overlay.take());
            match Overlay::new(host, format, width, height) {
                Ok(o) => self.overlay = Some(o),
                Err(e) => {
                    tracing::warn!(error = %e, "the settings menu's overlay could not be made");
                    self.failed = true;
                    return;
                }
            }
            self.canvas = Some(Canvas::new(width, height));
            self.changed = true;
        }
        let line = match (&line, self.line_at) {
            (Some(_), Some(at)) if self.painted.is_some() && at.elapsed() < Duration::from_millis(500) => self.painted.clone(),
            _ => line,
        };
        if self.painted != line {
            self.painted = line.clone();
            self.line_at = line.as_ref().map(|_| std::time::Instant::now());
            self.changed = true;
        }
        if self.cursor_painted != cursor {
            self.cursor_painted = cursor;
            self.changed = true;
        }
        if self.notice_painted != notice_on {
            self.notice_painted = notice_on;
            self.changed = true;
        }
        if self.alert_painted != alert_on.is_some() {
            self.alert_painted = alert_on.is_some();
            self.changed = true;
        }
        if self.changed {
            self.changed = false;
            let Some(mut canvas) = self.canvas.take() else { return };
            if open {
                self.paint(&mut canvas);
            } else {
                canvas.clear();
                let s = |v: f32| (v * height as f32 / 1080.0).round() as i32;
                if let Some(l) = &line {
                    let style = Style { face: Face::Heading, size: s(24.0) as u32, colour: WHITE, align: Align::Left, upper: true };
                    let (tw, _) = Canvas::measure(l, style);
                    canvas.rect(s(10.0), s(10.0), tw + s(20.0), s(36.0), Rgba(20, 12, 30, 170));
                    canvas.text(l, s(20.0), s(15.0), style);
                }
                if let Some((px, py)) = cursor {
                    canvas.cursor(px, py, (height as i32 / 720).max(1));
                }
                if notice_on {
                    paint_notice(&mut canvas, &self.notice);
                } else if let Some((kind, _)) = alert_on {
                    paint_alert(&mut canvas, kind, lang());
                }
                if let Some(t) = &toast_on {
                    paint_toast(&mut canvas, t, lang());
                }
            }
            if let Some(overlay) = &mut self.overlay {
                overlay.upload(list, &canvas);
            }
            self.canvas = Some(canvas);
        }
        if let Some(overlay) = &self.overlay {
            overlay.draw(host, list, back);
        }
    }
}

/// What an alert (`crate::alert`) says: its heading and its lines.
fn alert_text(kind: crate::alert::Kind, lang: Lang) -> (&'static str, Vec<String>) {
    use crate::alert::Kind;
    match kind {
        Kind::Commit => (
            L3("Pouca memória no Windows", "Windows is short of memory", "Poca memoria en Windows").get(lang),
            vec![
                L3(
                    "O Windows está quase sem memória livre, por isso o jogo fica lento ou parado.",
                    "Windows has almost no free memory left, so the game runs slow or stops.",
                    "Windows casi no tiene memoria libre, por eso el juego va lento o se detiene.",
                ).get(lang).to_owned(),
                L3(
                    "Feche programas pesados (navegador com muitas abas, outros jogos). Se continuar, aumente a memória virtual do Windows.",
                    "Close heavy programs (a browser with many tabs, other games). If it goes on, make Windows' virtual memory bigger.",
                    "Cierra programas pesados (navegador con muchas pestañas, otros juegos). Si sigue, aumenta la memoria virtual de Windows.",
                ).get(lang).to_owned(),
            ],
        ),
        Kind::Ram => (
            L3("A memória RAM está cheia", "The RAM is full", "La memoria RAM está llena").get(lang),
            vec![
                L3(
                    "O Windows está usando o disco no lugar da RAM, e é isso que trava o jogo.",
                    "Windows is using the disk in place of RAM, and that is what makes the game stutter.",
                    "Windows está usando el disco en lugar de la RAM, y eso es lo que traba el juego.",
                ).get(lang).to_owned(),
                L3(
                    "Feche programas pesados e ligue o Resizable BAR na BIOS (o sixmoon já economiza memória sozinho e põe cópias na placa de vídeo com ele).",
                    "Close heavy programs and turn Resizable BAR on in the BIOS (sixmoon already saves memory by itself and puts copies on the graphics card with it).",
                    "Cierra programas pesados y activa Resizable BAR en la BIOS (sixmoon ya ahorra memoria solo y pone copias en la tarjeta gráfica con él).",
                ).get(lang).to_owned(),
            ],
        ),
        Kind::Card => (
            L3("Memória da placa de vídeo ocupada", "The graphics card's memory is taken", "Memoria de la tarjeta gráfica ocupada").get(lang),
            vec![
                L3(
                    "Outros programas estão usando uns {gb} GB da memória da placa de vídeo, e o jogo fica com menos.",
                    "Other programs are using about {gb} GB of the graphics card's memory, and the game gets less.",
                    "Otros programas están usando unos {gb} GB de la memoria de la tarjeta gráfica, y el juego tiene menos.",
                ).get(lang).replace("{gb}", &format!("{:.1}", crate::alert::card_taken_gb())),
                L3(
                    "Feche o que não precisa (OBS, navegador, Discord com vídeo, outros jogos) para o FPS ficar estável.",
                    "Close what you don't need (OBS, a browser, Discord with video, other games) for a steady frame rate.",
                    "Cierra lo que no necesites (OBS, navegador, Discord con video, otros juegos) para que el FPS sea estable.",
                ).get(lang).to_owned(),
            ],
        ),
    }
}

/// An alert as a card at the top of the picture, as the start's notice, with a yellow edge.
fn paint_alert(canvas: &mut Canvas, kind: crate::alert::Kind, lang: Lang) {
    const AMBER: Rgba = Rgba(252, 211, 77, 255);
    let (heading, lines) = alert_text(kind, lang);
    let (w, h) = (canvas.w as i32, canvas.h as i32);
    let s = |v: f32| (v * h as f32 / 1080.0).round() as i32;
    let body = Style { face: Face::Body, size: s(22.0) as u32, colour: WHITE, align: Align::Left, upper: false };
    let head = Style { face: Face::Heading, size: s(20.0) as u32, colour: AMBER, align: Align::Left, upper: true };
    let box_w = s(860.0).min(w - s(40.0));
    let wrapped: Vec<String> = lines.iter().flat_map(|l| Canvas::wrap(l, box_w - s(56.0), body)).collect();
    let line_h = s(30.0);
    let box_h = s(70.0) + line_h * wrapped.len() as i32 + s(14.0);
    let (x, y) = ((w - box_w) / 2, s(36.0));
    canvas.rect(x, y, box_w, box_h, PANEL_DARK);
    canvas.rect(x, y, box_w, s(5.0), AMBER);
    canvas.text(&format!("SIXMOON: {heading}"), x + s(28.0), y + s(22.0), head);
    let mut yy = y + s(58.0);
    for line in &wrapped {
        canvas.text(line, x + s(28.0), yy, body);
        yy += line_h;
    }
}

/// A day as `dd/mm/yyyy` from unix seconds (the day in UTC).
fn day_of(unix: u64) -> String {
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = (unix / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{d:02}/{m:02}/{y}")
}

/// What the F1 menu says of an achievement: what it asks, its points, when it was earned, and
/// the totals.
fn achievement_about(entry: Option<&(crate::achieve::Entry, Option<u64>)>, lang: Lang) -> String {
    let Some((entry, at)) = entry else { return String::new() };
    let what = &entry.about[lang as usize];
    let when = match at {
        Some(at) if *at > 0 => T.achievement_got.get(lang).replace("{date}", &day_of(*at)),
        Some(_) => T.achievement_got.get(lang).replace(" {date}", "").replace("{date}", ""),
        None => T.achievement_not_yet.get(lang).to_owned(),
    };
    let (got, all, points, most) = crate::achieve::totals();
    let totals = T
        .achievement_totals
        .get(lang)
        .replace("{got}", &got.to_string())
        .replace("{all}", &all.to_string())
        .replace("{points}", &points.to_string())
        .replace("{most}", &most.to_string());
    format!("{what} {when} {totals}").trim().to_owned()
}

/// Why achievements are off now, if they are, in the player's language.
fn locked_text(lang: Lang) -> Option<String> {
    use crate::cheats::Reason;
    let i = match crate::cheats::locked()? {
        Reason::Cheats => 0,
        Reason::Mods => 1,
        Reason::MarkedSave => 2,
        Reason::NotOwnSave => 3,
    };
    Some(T.achievements_locked[i].get(lang).to_owned())
}

/// An achievement reached, as a card at the top right of the picture with a gold edge; the one
/// for all of them larger, all in gold.
fn paint_toast(canvas: &mut Canvas, toast: &crate::achieve::Toast, lang: Lang) {
    let e = &toast.entry;
    let (w, h) = (canvas.w as i32, canvas.h as i32);
    let s = |v: f32| (v * h as f32 / 1080.0).round() as i32;
    let head = Style { face: Face::Heading, size: s(if e.platinum { 24.0 } else { 20.0 }) as u32, colour: GOLD, align: Align::Left, upper: true };
    let name = Style { face: Face::Heading, size: s(if e.platinum { 34.0 } else { 28.0 }) as u32, colour: WHITE, align: Align::Left, upper: false };
    let body = Style { face: Face::Body, size: s(20.0) as u32, colour: DIM, align: Align::Left, upper: false };
    let box_w = s(if e.platinum { 720.0 } else { 600.0 }).min(w - s(40.0));
    let badge = s(if e.platinum { 92.0 } else { 76.0 });
    let text_x = s(24.0) + badge + s(20.0);
    let about = Canvas::wrap(&e.about[lang as usize], box_w - text_x - s(24.0), body);
    let box_h = (s(96.0) + s(26.0) * about.len().min(3) as i32 + s(16.0)).max(badge + s(40.0));
    let (x, y) = (w - box_w - s(36.0), s(36.0));
    canvas.rect(x, y, box_w, box_h, PANEL_DARK);
    canvas.rect(x, y, if e.platinum { box_w } else { s(6.0) }, s(6.0), GOLD);
    canvas.rect(x, y, s(6.0), box_h, GOLD);
    // The badge: a gold square with the points (a star for the one for all).
    let (bx, by) = (x + s(24.0), y + (box_h - badge) / 2);
    canvas.rect(bx, by, badge, badge, GOLD);
    if let Some(icon) = crate::achieve::icon(e.id) {
        // Its picture in a thin gold frame, when this PC has it.
        let edge = s(3.0).max(1);
        canvas.image(bx + edge, by + edge, badge - 2 * edge, (icon.w, icon.h, &icon.rgba), false);
    } else {
        let mark = if e.platinum { "★".to_owned() } else { e.points.to_string() };
        canvas.text(&mark, bx + badge / 2, by + badge / 2 - s(if e.platinum { 30.0 } else { 20.0 }), Style { face: Face::Heading, size: s(if e.platinum { 52.0 } else { 34.0 }) as u32, colour: INK, align: Align::Center, upper: true });
    }
    let heading = if e.platinum { T.achievement_platinum.get(lang) } else { T.achievement_card.get(lang) };
    canvas.text(heading, x + text_x, y + s(18.0), head);
    if !e.platinum {
        let points = T.achievement_points.get(lang).replace("{n}", &e.points.to_string());
        canvas.text(&points, x + box_w - s(24.0), y + s(18.0), Style { align: Align::Right, ..head });
    }
    canvas.text(&e.name, x + text_x, y + s(46.0), name);
    let mut yy = y + s(92.0);
    for line in about.iter().take(3) {
        canvas.text(line, x + text_x, yy, body);
        yy += s(26.0);
    }
}

/// The start's notice as a card at the top of the picture, in the menu's style.
fn paint_notice(canvas: &mut Canvas, lines: &[String]) {
    let (w, h) = (canvas.w as i32, canvas.h as i32);
    let s = |v: f32| (v * h as f32 / 1080.0).round() as i32;
    let body = Style { face: Face::Body, size: s(22.0) as u32, colour: WHITE, align: Align::Left, upper: false };
    let head = Style { face: Face::Heading, size: s(20.0) as u32, colour: PINK, align: Align::Left, upper: true };
    let box_w = s(860.0).min(w - s(40.0));
    let wrapped: Vec<String> = lines.iter().flat_map(|l| Canvas::wrap(l, box_w - s(56.0), body)).collect();
    let line_h = s(30.0);
    let box_h = s(70.0) + line_h * wrapped.len() as i32 + s(14.0);
    let (x, y) = ((w - box_w) / 2, s(36.0));
    canvas.rect(x, y, box_w, box_h, PANEL_DARK);
    canvas.rect(x, y, box_w, s(5.0), PINK);
    canvas.text("SIXMOON", x + s(28.0), y + s(22.0), head);
    let mut yy = y + s(58.0);
    for line in &wrapped {
        canvas.text(line, x + s(28.0), yy, body);
        yy += line_h;
    }
}

/// A string as JSON writes it.
fn json_str(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A text in the three languages as a JSON array `[pt, en, es]`.
fn json_l3(t: &L3) -> String {
    format!("[{},{},{}]", json_str(t.0), json_str(t.1), json_str(t.2))
}

fn json_tx(t: &crate::cheats::Tx) -> String {
    format!("[{},{},{}]", json_str(t.0), json_str(t.1), json_str(t.2))
}

/// Everything the launcher (`sixmoon launcher`) shows of the settings, in one JSON object: the
/// tabs, every setting of this menu with its values and what it does in the three languages,
/// the controls and the bindings' names, and what this PC has with the settings recommended
/// for it. The launcher builds its pages from it, so the menu and the launcher say the same.
pub(crate) fn launcher_json() -> String {
    let mut out = String::from("{");
    out.push_str("\"tabs\":[");
    out.push_str(&T.tabs.iter().map(json_l3).collect::<Vec<_>>().join(","));
    out.push_str("],\"items\":[");
    let items: Vec<String> = ITEMS
        .iter()
        .map(|i| {
            let values: Vec<String> =
                i.values.iter().map(|(v, l)| format!("[{},{}]", json_str(v), json_l3(l))).collect();
            format!(
                "{{\"var\":{},\"tab\":{},\"label\":{},\"about\":{},\"live\":{},\"values\":[{}]}}",
                json_str(i.var),
                i.tab,
                json_l3(&i.label),
                json_l3(&i.about),
                i.live,
                values.join(",")
            )
        })
        .collect();
    out.push_str(&items.join(","));
    out.push_str("],\"controls\":[");
    let sections: Vec<String> = CONTROLS
        .iter()
        .map(|(head, keys)| {
            let rows: Vec<String> = keys
                .iter()
                .map(|k| match k.action {
                    Some(a) => format!(
                        "{{\"action\":{},\"default\":{},\"what\":{}}}",
                        json_str(ACTIONS[a].0),
                        json_str(&key_written(ACTIONS[a].1)),
                        json_l3(&k.what)
                    ),
                    None => format!("{{\"key\":{},\"what\":{}}}", json_str(k.key), json_l3(&k.what)),
                })
                .collect();
            format!("{{\"head\":{},\"rows\":[{}]}}", json_l3(head), rows.join(","))
        })
        .collect();
    out.push_str(&sections.join(","));
    let pc = Pc::read();
    let rec: Vec<String> = recommend(&pc).iter().map(|(k, v)| format!("[{},{}]", json_str(k), json_str(v))).collect();
    let modes: Vec<String> = presets(&pc)
        .iter()
        .map(|(name, values)| {
            let values: Vec<String> = values.iter().map(|(k, v)| format!("[{},{}]", json_str(k), json_str(v))).collect();
            format!("{{\"id\":{},\"values\":[{}]}}", json_str(name), values.join(","))
        })
        .collect();
    out.push_str(&format!("],\"presets\":[{}],\"locked_tabs\":[0,1", modes.join(",")));
    out.push_str(&format!(
        "],\"pc\":{{\"cpu\":{},\"threads\":{},\"ram_mb\":{},\"gpu\":{},\"vram_mb\":{}}},\"recommended\":[{}],\"achievements\":[{}],\"cheats\":[{}],\"cheat_warning\":{}}}",
        json_str(&pc.cpu),
        pc.threads,
        pc.ram_mb,
        json_str(&pc.gpu),
        pc.vram_mb,
        rec.join(","),
        achievements_json(),
        // The toggles (the launcher can switch those on for the start), with their page.
        crate::cheats::ROWS
            .iter()
            .filter(|r| r.kind == crate::cheats::Kind::Toggle)
            .map(|r| format!(
                "{{\"id\":{},\"page\":{},\"name\":{},\"about\":{},\"toggle\":true}}",
                json_str(r.id),
                json_tx(&r.page.title()),
                json_tx(&r.name),
                json_tx(&r.about)
            ))
            .collect::<Vec<_>>()
            .join(","),
        json_tx(&crate::cheats::WARNING)
    ));
    out
}

/// The achievements for the launcher's page: each with when it was reached (unix seconds, 0 if
/// not yet). Their names and texts come from the list on this PC, never from here.
fn achievements_json() -> String {
    crate::achieve::all()
        .iter()
        .map(|(e, at)| {
            format!(
                "{{\"id\":{},\"points\":{},\"name\":{},\"about\":[{},{},{}],\"platinum\":{},\"hidden\":{},\"at\":{}}}",
                e.id,
                e.points,
                json_str(&e.name),
                json_str(&e.about[0]),
                json_str(&e.about[1]),
                json_str(&e.about[2]),
                e.platinum,
                e.hidden,
                at.unwrap_or(0)
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> Menu {
        let values: Vec<String> = ITEMS.iter().map(|_| String::new()).collect();
        Menu { started: values.clone(), at_start: values.clone(), values, tab: 0, at: 0, note: String::new(), changed: false, painted: None, line_at: None, overlay: None, canvas: None, failed: false, hits: Vec::new(), pointer: None, top: 0, cursor_painted: None, notice: Vec::new(), notice_since: None, notice_painted: false, alert: None, alert_painted: false, toast: None, toast_painted: false, asking: false, asking_preload: false, preload_again: false, preload_asked: false, asking_recommend: false, recommend_asked: false, pc: None, capturing: None, bindings: Vec::new(), side: false, last_side: false }
    }

    #[test]
    fn the_list_moves_only_when_the_pick_leaves_the_rows_shown() {
        // 30 rows, 10 shown from row 5: picking the last row shown (the pointer resting low)
        // leaves the list where it is.
        assert_eq!(shown_from(5, 14, 30, 10), 5);
        assert_eq!(shown_from(5, 5, 30, 10), 5);
        // One past it (the wheel, a key) moves the list one row, and so up.
        assert_eq!(shown_from(5, 15, 30, 10), 6);
        assert_eq!(shown_from(5, 4, 30, 10), 4);
        // A jump (a new page, wrapping round) shows the pick, never past the end.
        assert_eq!(shown_from(0, 29, 30, 10), 20);
        assert_eq!(shown_from(20, 0, 30, 10), 0);
        assert_eq!(shown_from(25, 3, 8, 10), 0);
    }

    #[test]
    fn a_change_is_saved_at_once_however_the_game_was_started() {
        let home = std::env::temp_dir().join(format!("sixmoon-menu-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        // SAFETY: no other test in this crate reads these two.
        unsafe {
            std::env::remove_var("SIXMOON_MENU_FILE");
            std::env::set_var("SIXMOON_HOME", &home);
        }
        let mut menu = menu();
        let dlss = ITEMS.iter().position(|i| i.var == "SIXMOON_MENU_DLSS").expect("in the menu");
        menu.change_and_save(dlss, 1);
        let text = std::fs::read_to_string(home.join("sixmoon-settings.txt")).expect("saved without a save line");
        assert!(text.contains("SIXMOON_MENU_DLSS=quality"), "{text}");
        assert_eq!(menu.note, T.saved_when_exe.get(lang()));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The launcher's data reads as JSON: balanced, every setting in it.
    #[test]
    fn the_launchers_data_holds_every_setting() {
        let text = launcher_json();
        assert!(text.starts_with('{') && text.ends_with('}'));
        for item in ITEMS {
            assert!(text.contains(&format!("\"var\":\"{}\"", item.var)), "{}", item.var);
        }
        assert_eq!(text.matches('{').count(), text.matches('}').count());
        assert_eq!(json_str("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
    }

    #[test]
    fn every_tab_has_rows_and_every_item_a_tab() {
        // The achievements' rows come from the list on this PC, which a bare runner has not.
        for tab in F1_TABS.into_iter().chain([CONTROLS_TAB]).filter(|&t| t != ACHIEVEMENTS_TAB) {
            assert!(!rows_of(tab).is_empty(), "tab {tab}");
        }
        assert!(rows_of(2).is_empty(), "the speed tab has no settings: all of it is always on");
        for item in ITEMS {
            assert!(item.tab < TABS, "{}", item.var);
            assert!(!item.about.0.is_empty() && !item.about.1.is_empty() && !item.about.2.is_empty(), "{}", item.var);
        }
        assert_eq!(ITEMS.iter().filter(|i| i.var == MFG).count(), 1);
        assert_eq!(ITEMS.iter().filter(|i| i.var == LANG_VAR).count(), 1);
    }

    #[test]
    fn values_cycle_both_ways() {
        let mut menu = menu();
        menu.values = ITEMS.iter().map(|i| i.values[0].0.to_owned()).collect();
        menu.started = menu.values.clone();
        let n = ITEMS[0].values.len();
        for _ in 0..n {
            menu.change(0, 1);
        }
        assert_eq!(menu.values[0], ITEMS[0].values[0].0);
        menu.change(0, -1);
        assert_eq!(menu.values[0], ITEMS[0].values[n - 1].0);
    }

    #[test]
    fn the_recommendation_follows_the_pc() {
        let pc = |gpu: &str, vram_gb: u64, ram_gb: u64| Pc { cpu: "x".into(), threads: 16, ram_mb: ram_gb * 1024, gpu: gpu.into(), vram_mb: vram_gb * 1024 };
        let get = |r: &[(&str, &str)], var: &str| r.iter().find(|(v, _)| *v == var).map(|(_, x)| *x).unwrap_or("?").to_owned();
        let big = recommend(&pc("NVIDIA GeForce RTX 5090", 32, 64));
        assert_eq!((get(&big, "SIXMOON_MENU_CONSOLE"), get(&big, "SIXMOON_MENU_DLSS"), get(&big, "SIXMOON_MENU_FRAMEGEN")), ("series-x".into(), "quality".into(), "4".into()));
        let friend = recommend(&pc("NVIDIA GeForce RTX 5060 Ti", 16, 16));
        assert_eq!((get(&friend, "SIXMOON_MENU_CONSOLE"), get(&friend, "SIXMOON_MENU_DLSS"), get(&friend, "SIXMOON_MENU_FRAMEGEN")), ("series-s".into(), "performance".into(), "4".into()));
        let ti = recommend(&pc("NVIDIA GeForce RTX 4070 Ti", 12, 32));
        assert_eq!(get(&ti, "SIXMOON_MENU_CONSOLE"), "series-x");
        let old = recommend(&pc("NVIDIA GeForce RTX 3070", 8, 32));
        assert_eq!((get(&old, "SIXMOON_MENU_DLSS"), get(&old, "SIXMOON_MENU_FRAMEGEN")), ("balanced".into(), "0".into()));
        // The target 1080p profile: keep the lighter Series S resources on
        // 8 GB, but prefer DLSS Balanced over Performance for image quality.
        let target = recommend(&pc("NVIDIA GeForce RTX 3060 Ti", 8, 25));
        assert_eq!(
            (get(&target, "SIXMOON_MENU_CONSOLE"), get(&target, "SIXMOON_MENU_DLSS"), get(&target, "SIXMOON_MENU_FRAMEGEN"), get(&target, "SIXMOON_MENU_FPS")),
            ("series-s".into(), "balanced".into(), "0".into(), "60".into())
        );
        // Older Turing 60-class cards retain the conservative Performance mode.
        let turing = recommend(&pc("NVIDIA GeForce RTX 2060", 8, 16));
        assert_eq!(get(&turing, "SIXMOON_MENU_DLSS"), "performance");
        let amd = recommend(&pc("AMD Radeon RX 7900 XTX", 24, 64));
        assert_eq!(get(&amd, "SIXMOON_MENU_DLSS"), "off");
        // Every value is one the menu has.
        for r in [big, friend, old, amd] {
            for (var, value) in r {
                let item = ITEMS.iter().find(|i| i.var == var).unwrap_or_else(|| panic!("{var} in the menu"));
                assert!(index_of(item, value).is_some(), "{var}={value}");
            }
        }
        assert_eq!(rtx_model("NVIDIA GeForce RTX 4070 SUPER"), Some(4070));
    }

    #[test]
    fn locales_map_to_languages() {
        assert_eq!(lang_of_locale("pt-BR"), Lang::Pt);
        assert_eq!(lang_of_locale("es-MX"), Lang::Es);
        assert_eq!(lang_of_locale("en-GB"), Lang::En);
        assert_eq!(lang_of_locale(""), Lang::En);
    }

    #[test]
    fn the_menu_paints_in_every_language() {
        let mut canvas = Canvas::new(640, 360);
        let mut menu = menu();
        menu.paint(&mut canvas);
    }

    #[test]
    fn f4s_panel_leaves_the_game_in_view_at_the_left() {
        let (w, h) = (1280usize, 720usize);
        let mut canvas = Canvas::new(w as u32, h as u32);
        let mut menu = menu();
        menu.go_tab(CHEATS_TAB);
        menu.side = true;
        menu.paint(&mut canvas);
        let pixels = canvas.pixels();
        let alpha = |x: usize, y: usize| pixels[(y * w + x) * 4 + 3];
        assert_eq!(alpha(100, h / 2), 0, "the left of the picture is the game's");
        assert!(alpha(w - 100, h / 2) > 0, "the panel is at the right");
        assert!(!menu.hits.is_empty() && menu.hits.iter().all(|hit| hit.x as usize > w / 2), "every click lands in the panel");
    }

    #[test]
    fn modes_lock_the_picture_and_set_their_values() {
        let big = Pc { gpu: "NVIDIA GeForce RTX 5090".into(), ram_mb: 64 * 1024, vram_mb: 32 * 1024, ..Default::default() };
        let [quality, balanced, performance, max, portwatch] = presets(&big);
        fn dlss(m: &(&'static str, Vec<(&'static str, &'static str)>)) -> Option<&'static str> {
            m.1.iter().find(|(k, _)| *k == "SIXMOON_MENU_DLSS").map(|(_, v)| *v)
        }
        assert_eq!((dlss(&quality), dlss(&balanced), dlss(&performance)), (Some("dlaa"), Some("quality"), Some("performance")));
        assert!(quality.1.contains(&("SIXMOON_MENU_RES", "4k")) && quality.1.contains(&("SIXMOON_MENU_CONSOLE", "series-x")));
        assert!(performance.1.contains(&("SIXMOON_MENU_CONSOLE", "series-s")));
        assert!(performance.1.contains(&("SIXMOON_MENU_FRAMEGEN", "4")), "4x on an RTX 50: its 6x renders fewer frames");
        // The ends do not follow the PC: a small one gets the same Quality and Performance.
        let small = Pc { gpu: "NVIDIA GeForce RTX 3060".into(), ram_mb: 16 * 1024, vram_mb: 8 * 1024, ..Default::default() };
        let [q2, _, p2, _, _] = presets(&small);
        assert_eq!((dlss(&q2), dlss(&p2)), (Some("dlaa"), Some("performance")));
        assert!(q2.1.contains(&("SIXMOON_MENU_RES", "4k")) && p2.1.contains(&("SIXMOON_MENU_FRAMEGEN", "2")));
        // Portwatch test: the 1440 lines inside a 4K output, Series X, no frame generation.
        assert_eq!(portwatch.0, "portwatch");
        assert_eq!(dlss(&portwatch), Some("quality"));
        assert!(portwatch.1.contains(&("SIXMOON_MENU_RES", "4k")) && portwatch.1.contains(&("SIXMOON_MENU_CONSOLE", "series-x")));
        assert!(portwatch.1.contains(&("SIXMOON_MENU_FRAMEGEN", "0")), "the site asks for no frame generation");
        assert!(portwatch.1.contains(&("SIXMOON_AMBIENT_ALPHA", "")), "particle light off in the Portwatch test, for the frame rate");
        assert!(balanced.1.iter().all(|(k, _)| *k != "SIXMOON_AMBIENT_ALPHA"), "the other modes keep Darner's particle light");
        assert_eq!(max.0, "max");
        assert!(max.1.contains(&("SIXMOON_AMBIENT_ALPHA", "")), "max performance has no particle light");
        assert!(performance.1.iter().all(|v| max.1.contains(v)), "max performance is performance, and more");
        for (_, values) in [&quality, &balanced, &performance, &max, &portwatch] {
            assert!(values.contains(&("SIXMOON_DXR", "")), "ray tracing off in every mode");
            assert!(values.iter().all(|(k, _)| *k != "SIXMOON_MNK" && *k != "SIXMOON_FULLSCREEN"), "controls and the screen are the player's");
            for (k, _) in values {
                assert!(ITEMS.iter().any(|i| i.var == *k && (locked_by_mode(i) || FREE_IN_MODES.contains(k))), "{k} is a setting of a mode's tabs");
            }
        }
        // In a mode the picture does not move; Custom frees it.
        let mut menu = menu();
        menu.values = ITEMS.iter().map(|i| i.values[0].0.to_owned()).collect();
        menu.pc = Some(big);
        let mode = ITEMS.iter().position(|i| i.var == PRESET).expect("listed");
        let dlss_at = ITEMS.iter().position(|i| i.var == "SIXMOON_MENU_DLSS").expect("listed");
        menu.change(mode, 1);
        assert_eq!(menu.values[mode], "quality");
        assert_eq!(menu.values[dlss_at], "dlaa");
        menu.change(dlss_at, 1);
        assert_eq!(menu.values[dlss_at], "dlaa", "locked");
        assert_eq!(menu.note, T.preset_locked.get(lang()));
        menu.change(mode, -1);
        assert_eq!(menu.values[mode], "");
        menu.change(dlss_at, 1);
        assert_ne!(menu.values[dlss_at], "dlaa", "free again");
        // A mode puts back what was changed in its tabs (a lifted shadow, early depth off) and
        // leaves the other tabs alone.
        let lift = ITEMS.iter().position(|i| i.var == "SIXMOON_SHADOW_LIFT").expect("listed");
        let relay = ITEMS.iter().position(|i| i.var == "SIXMOON_EARLY_DEPTH").expect("listed");
        let mnk = ITEMS.iter().position(|i| i.var == "SIXMOON_MNK").expect("listed");
        menu.values[lift] = "0.3".to_owned();
        menu.values[relay] = String::new();
        menu.values[mnk] = "1".to_owned();
        menu.change(mode, 1);
        assert_eq!((menu.values[lift].as_str(), menu.values[relay].as_str()), (DEFAULT_MARK, DEFAULT_MARK));
        assert_eq!(menu.values[mnk], "1", "controls are the player's");
        assert_eq!(menu.values[dlss_at], "dlaa", "the mode's own value over the default");
        assert_eq!(shown_value(&ITEMS[relay], &menu.values[relay], Lang::En), "default");
        // The light brought from Darner can be changed in a mode, and picking a mode puts it back.
        for var in FREE_IN_MODES {
            let at = ITEMS.iter().position(|i| i.var == var).expect("listed");
            let before = menu.values[at].clone();
            menu.change(at, 1);
            assert_ne!(menu.values[at], before, "{var} changes in a mode");
            menu.change(mode, 1);
            menu.change(mode, -1);
            assert_eq!(menu.values[at], DEFAULT_MARK, "{var} is put back by a mode");
        }
    }

    #[test]
    fn frame_generation_needs_dlss_on() {
        let mut menu = menu();
        menu.values = ITEMS.iter().map(|i| i.values[0].0.to_owned()).collect();
        let at = |var: &str| ITEMS.iter().position(|i| i.var == var).expect("listed");
        let (dlss, fg) = (at("SIXMOON_MENU_DLSS"), at("SIXMOON_MENU_FRAMEGEN"));
        menu.values[fg] = "2".to_owned();
        // to DLSS off (its last value): frame generation goes off with it
        menu.change(dlss, -1);
        assert_eq!((menu.values[dlss].as_str(), menu.values[fg].as_str()), ("off", "0"));
        // and stays off while DLSS is
        menu.change(fg, 1);
        assert_eq!(menu.values[fg], "0");
        assert_eq!(menu.note, T.framegen_needs_dlss.get(lang()));
        menu.change(dlss, 1);
        menu.change(fg, 1);
        assert_eq!(menu.values[fg], "2");
    }

    #[test]
    fn keys_and_sensitivity_need_mouse_and_keyboard() {
        let sens = ITEMS.iter().position(|i| i.var == "SIXMOON_MOUSE_SENS").expect("listed");
        let with = |mnk: &str| {
            let values: Vec<String> = ITEMS.iter().map(|i| if i.var == "SIXMOON_MNK" { mnk.to_owned() } else { String::new() }).collect();
            note_mnk(&values);
            rows_of(CONTROLS_TAB)
        };
        let off = with("");
        assert!(!off.iter().any(|r| matches!(r, Row::Key(..)) || *r == Row::Item(sens)));
        let on = with("1");
        assert!(on.iter().any(|r| matches!(r, Row::Key(..))) && on.contains(&Row::Item(sens)));
        note_mnk(&[]);
    }

    #[test]
    fn a_saved_change_that_needs_a_restart_stays_marked_until_the_next_start() {
        let mut menu = menu();
        let rays = ITEMS.iter().position(|i| i.var == "SIXMOON_DXR").expect("listed");
        let fps = ITEMS.iter().position(|i| i.var == "SIXMOON_FPS_LINE").expect("listed");
        menu.values = ITEMS.iter().map(|i| i.values[0].0.to_owned()).collect();
        menu.at_start = menu.values.clone();
        menu.values[rays] = "1".into();
        menu.values[fps] = "1".into();
        // Saved: no '*' any more, but this run still has its ray tracing off.
        menu.started = menu.values.clone();
        assert!(menu.waits_for_restart(rays));
        // A live setting changes at once.
        assert!(!menu.waits_for_restart(fps));
        menu.values[rays] = menu.at_start[rays].clone();
        assert!(!menu.waits_for_restart(rays));
        let mut canvas = Canvas::new(1920, 1080);
        menu.values[rays] = "1".into();
        menu.paint(&mut canvas);
    }

    #[test]
    fn clicks_land_on_tabs_rows_arrows_and_buttons() {
        let mut canvas = Canvas::new(1920, 1080);
        let mut menu = menu();
        menu.values = ITEMS.iter().map(|i| i.values[0].0.to_owned()).collect();
        menu.started = menu.values.clone();
        menu.at_start = menu.values.clone();
        menu.paint(&mut canvas);
        let at = |click: Click| {
            let h = menu.hits.iter().find(|h| h.click == click).expect("painted");
            (h.x + h.w / 2, h.y + h.h / 2)
        };
        // CONTROLS is the launcher's: no tab of it in F1.
        assert!(!menu.hits.iter().any(|h| h.click == Click::Tab(CONTROLS_TAB)));
        // The SYSTEM tab's middle: its tab.
        let p = at(Click::Tab(4));
        let click = menu.hits.iter().find(|h| h.holds(p)).map(|h| h.click);
        assert_eq!(click, Some(Click::Tab(4)));
        menu.click(Click::Tab(4));
        assert_eq!(menu.tab, 4);
        assert!(rows_of(4)[menu.at].pickable());
        menu.paint(&mut canvas);
        // (The key rows of our own input module are not shown: the keys are in bindings.ini.)
        // The arrows of the first row change its value both ways.
        let before = menu.values.clone();
        let i = match rows_of(4)[menu.at] {
            Row::Item(i) => i,
            other => panic!("{other:?}"),
        };
        menu.click(Click::More(0));
        assert_eq!(menu.values[i], ITEMS[i].values[1].0);
        menu.click(Click::Less(0));
        assert_eq!(menu.values, before);
        assert!(menu.hits.iter().any(|h| h.click == Click::Save));
        // A save after a change that needs a restart asks; No keeps the menu, Yes would restart.
        let home = std::env::temp_dir().join(format!("sixmoon-menu-ask-{}", std::process::id()));
        // SAFETY: no other test in this crate reads these two at the same time as the save test (serial by name).
        unsafe {
            std::env::remove_var("SIXMOON_MENU_FILE");
            std::env::set_var("SIXMOON_HOME", &home);
        }
        menu.click(Click::Save);
        assert!(!menu.asking, "nothing changed");
        menu.click(Click::More(0));
        menu.click(Click::Save);
        assert!(menu.asking, "a change that applies at the next start");
        menu.paint(&mut canvas);
        assert!(menu.hits.iter().all(|h| matches!(h.click, Click::Yes | Click::No)));
        menu.click(Click::No);
        assert!(!menu.asking);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// `SIXMOON_MENU_SNAPSHOT=<folder>`: the menu at 1920x1080, every tab, as raw RGBA
    /// files in that folder (to look at the layout without the game).
    #[test]
    fn snapshot_when_asked() {
        let Some(folder) = std::env::var_os("SIXMOON_MENU_SNAPSHOT") else { return };
        let folder = std::path::PathBuf::from(folder);
        let mut canvas = Canvas::new(1920, 1080);
        let mut menu = menu();
        menu.values = ITEMS.iter().map(|i| i.values[0].0.to_owned()).collect();
        if let Some(i) = ITEMS.iter().position(|i| i.var == LANG_VAR) {
            menu.values[i] = "ja-JP".to_owned();
        }
        menu.started = menu.values.clone();
        for tab in F1_TABS {
            menu.go_tab(tab);
            menu.at = step_rows(&rows_of(tab), menu.at, 1);
            // The pointer over the second tab's box, and the cursor drawn.
            menu.pointer = Some((260, 100));
            menu.paint(&mut canvas);
            std::fs::write(folder.join(format!("tab{tab}.rgba")), canvas.pixels()).expect("written");
        }
        // F4's panel at the right.
        menu.go_tab(CHEATS_TAB);
        menu.side = true;
        menu.paint(&mut canvas);
        std::fs::write(folder.join("side.rgba"), canvas.pixels()).expect("written");
        // A list's page, searched.
        crate::cheats::open(crate::cheats::Page::Cars, 0);
        for c in "sp".chars() {
            crate::cheats::search_type(c);
        }
        menu.after_search();
        menu.paint(&mut canvas);
        std::fs::write(folder.join("side-search.rgba"), canvas.pixels()).expect("written");
        crate::cheats::home_page();
        menu.side = false;
        menu.go_tab(0);
        menu.asking = true;
        menu.pointer = Some((1180, 640));
        menu.paint(&mut canvas);
        std::fs::write(folder.join("ask.rgba"), canvas.pixels()).expect("written");
        menu.asking = false;
        menu.asking_preload = true;
        menu.paint(&mut canvas);
        std::fs::write(folder.join("preload.rgba"), canvas.pixels()).expect("written");
        menu.asking_preload = false;
        menu.asking_recommend = true;
        menu.pc = Some(Pc { cpu: "AMD Ryzen 7 9800X3D 8-Core Processor".into(), threads: 16, ram_mb: 16 * 1024, gpu: "NVIDIA GeForce RTX 5060 Ti".into(), vram_mb: 16 * 1024 });
        menu.paint(&mut canvas);
        std::fs::write(folder.join("recommend.rgba"), canvas.pixels()).expect("written");
        canvas.clear();
        paint_notice(&mut canvas, &[
            notice_line("GPU: NVIDIA GEFORCE RTX 5060 TI", lang()),
            notice_line("FRAME GEN: DLSS, SUPPORTED HERE (F1 MENU: 2X-6X)", lang()),
            L3("Primeira vez desta versão: 30 segundos depois de entrar no jogo, ele reinicia sozinho uma vez (um aquecimento que tira os engasgos).", "", "").get(Lang::Pt).to_owned(),
        ]);
        std::fs::write(folder.join("notice.rgba"), canvas.pixels()).expect("written");
    }
}
