//! Os botões das áreas de trabalho de um monitor e o que cada clique ou rolagem pede ao Sway.
//!
//! O que se vê é o de hoje, na Waybar com o nosso config (conferido no código da 0.12, 0.15 e 0.16): as nove áreas do
//! monitor, sempre, e as outras que estão nele, na ordem do Sway.
use swaydesk_workspaces_logic::{area_name, quotable, shown, Workspace};

/// Onde está a área de um botão.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum At {
    Here,
    /// Noutro monitor, com este nome (o 3 da primeira tela pode ser a "3: web")
    Elsewhere(String),
    /// Ainda não existe: o Sway a cria. `ours`: é deste monitor pelos grupos, e não onde a pessoa a prendeu no config
    Nowhere { ours: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    /// O nome da área no Sway
    pub name: String,
    pub label: String,
    pub focused: bool,
    /// Sem janelas: ainda não existe ou está à vista, vazia
    pub empty: bool,
    pub urgent: bool,
    /// À vista neste monitor
    pub visible: bool,
    pub at: At,
}

/// O número de uma área, como o Sway o lê: os algarismos do começo do nome.
fn number(name: &str) -> Option<i32> {
    let end = name.bytes().take_while(u8::is_ascii_digit).count();
    name[..end].parse().ok()
}

/// Os botões da barra do monitor `output`. Sem os grupos (o serviço desligado, ou as áreas presas pela pessoa), todo monitor
/// mostra de 1 a 9, como sempre. Um monitor que ainda não está nos grupos acabou de voltar: só as áreas que já estão nele.
pub fn buttons(all: &[Workspace], groups: &[(String, usize)], output: &str) -> Vec<Button> {
    let here: Vec<&Workspace> = all.iter().filter(|w| w.output == output).collect();
    let group = if groups.is_empty() { Some(0) } else { groups.iter().find(|(name, _)| name == output).map(|(_, group)| *group) };
    let mut list: Vec<Button> = here
        .iter()
        .map(|w| Button { name: w.name.clone(), label: shown(&w.name), focused: w.focused, empty: w.empty, urgent: w.urgent, visible: w.visible, at: At::Here })
        .collect();
    for (group, area) in group.into_iter().flat_map(|group| (1..=9).map(move |area| (group, area))) {
        let name = area_name(group, area);
        // O Super+3 da primeira tela vai para a "3: web" da pessoa: um "3" ao lado dela seria outra área
        let taken = |w: &&Workspace| w.name == name || (group == 0 && number(&w.name) == i32::try_from(area).ok());
        if !here.iter().any(taken) {
            // A de nome igual antes da "3: web" ou "3 web"
            let there = all.iter().find(|w| w.name == name).or_else(|| all.iter().find(taken));
            let at = there.map_or(At::Nowhere { ours: !groups.is_empty() }, |w| At::Elsewhere(w.name.clone()));
            list.push(Button { label: shown(&name), name, focused: false, empty: true, urgent: false, visible: false, at });
        }
    }
    // Pelo número e, sem ele, no fim, na ordem do Sway (a ordenação é estável)
    list.sort_by_key(|b| number(&b.name).map_or((1, 0, String::new()), |n| (0, n, b.name.clone())));
    list
}

/// O comando que abre a área do botão, na barra do monitor `output`, ou None se o nome não cabe num comando. Uma que ainda não
/// existe nasce neste monitor, mesmo com o foco em outro. Fixada antes de uma troca de portas, o Sway a criaria no de antes: a
/// nossa vem para cá; a que a pessoa prendeu a um monitor abre nele.
pub fn go(button: &Button, output: &str) -> Option<String> {
    let name = if let At::Elsewhere(name) = &button.at { name } else { &button.name };
    let open = if quotable(name) {
        format!("workspace --no-auto-back-and-forth \"{name}\"")
    } else {
        // Um "3 $web" em outro monitor: o número dispensa o nome
        let plain = matches!(button.at, At::Elsewhere(_)).then(|| button.name.parse::<u32>().ok())??;
        format!("workspace --no-auto-back-and-forth number {plain}")
    };
    Some(match button.at {
        At::Nowhere { ours } if quotable(output) => {
            let bring = if ours { format!("; move workspace to output \"{output}\"") } else { String::new() };
            format!("focus output \"{output}\"; {open}{bring}")
        }
        _ => open,
    })
}

/// O botão de um passo da rolagem: o seguinte (para baixo ou para a direita) ou o anterior deste monitor, contado do `from` (o
/// passo que o Sway ainda não mostrou) ou da área à vista nele, mesmo com o foco em outro. Passa pelas vazias e dá a volta nas
/// pontas; pula as que estão em outro monitor, que levariam o foco embora, e as que não cabem num comando.
pub fn scroll<'a>(list: &'a [Button], from: Option<&str>, next: bool) -> Option<&'a Button> {
    let at = from.and_then(|name| list.iter().position(|b| b.name == name)).or_else(|| list.iter().position(|b| b.visible))?;
    let step = |n: usize| (if next { at + n } else { at + list.len() - n }) % list.len();
    (1..list.len()).map(|n| &list[step(n)]).find(|b| !matches!(b.at, At::Elsewhere(_)) && quotable(&b.name))
}

/// O que falta para um passo da rolagem: uma roda anda por dentes, um touchpad por pontos da tela. A Waybar dava um passo a cada
/// evento, e um gesto no touchpad atravessava várias áreas.
#[derive(Debug, Default)]
pub struct Wheel {
    moved: f64,
}

/// Os pontos que valem um dente da roda
const NOTCH: f64 = 40.0;

impl Wheel {
    /// Soma um evento e diz se ele completa um passo: Some(true) para a área seguinte. O eixo que andou mais é o que vale.
    pub fn push(&mut self, dx: f64, dy: f64, points: bool) -> Option<bool> {
        let turned = if dx.abs() > dy.abs() { dx } else { dy };
        let delta = if points { turned / NOTCH } else { turned };
        // Quem muda de sentido não paga o resto do outro
        self.moved = if delta * self.moved < 0.0 { delta } else { self.moved + delta };
        // Uma folga: as frações de uma roda de alta resolução não somam 1 exato
        (self.moved.abs() > 0.99).then(|| std::mem::take(&mut self.moved) > 0.0)
    }

    /// O gesto acabou.
    pub fn end(&mut self) {
        self.moved = 0.0;
    }
}

/// O texto do modo do Sway, ou None no de sempre, que não aparece.
pub fn mode(name: &str) -> Option<&str> {
    (!name.is_empty() && name != "default").then_some(name)
}

#[cfg(test)]
mod tests;
