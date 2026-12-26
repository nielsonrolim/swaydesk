//! Quem está na bandeja: o que o watcher recebe no registro e o que sai quando o dono do nome some.

/// Um watcher é aberto a qualquer programa da sessão: além disto, o registro é ignorado.
pub const MAX_ITEMS: usize = 64;
/// Um programa tem um ou dois ícones: além disto, é abuso.
pub const MAX_PER_OWNER: usize = 8;
const DEFAULT_PATH: &str = "/StatusNotifierItem";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Nome no barramento (conhecido ou único).
    pub service: String,
    pub path: String,
}

impl Item {
    /// O argumento do RegisterStatusNotifierItem: um nome (Qt, Electron), ou só o caminho (AppIndicator), e
    /// aí o dono é quem chamou.
    pub fn from_registration(arg: &str, sender: &str) -> Option<Item> {
        if arg.starts_with('/') {
            Item::checked(sender, arg)
        } else {
            Item::from_listed(arg)
        }
    }

    /// Uma entrada do RegisteredStatusNotifierItems: "nome" ou "nome/caminho".
    pub fn from_listed(entry: &str) -> Option<Item> {
        match entry.find('/') {
            Some(at) => Item::checked(&entry[..at], &entry[at..]),
            None => Item::checked(entry, DEFAULT_PATH),
        }
    }

    fn checked(service: &str, path: &str) -> Option<Item> {
        let ok = gio::dbus_is_name(service) && gio::glib::Variant::is_object_path(path) && path != "/";
        ok.then(|| Item { service: service.into(), path: path.into() })
    }

    pub fn id(&self) -> String {
        format!("{}{}", self.service, self.path)
    }
}

#[derive(Default)]
pub struct Registry {
    items: Vec<(Item, String)>, // item e o nome único do dono
}

impl Registry {
    pub fn contains(&self, item: &Item) -> bool {
        self.items.iter().any(|(i, _)| i == item)
    }

    /// No limite do programa, sai o item mais antigo dele para o novo entrar (um ícone religado troca de caminho sem
    /// o nome sair do barramento). Devolve o que saiu.
    pub fn evict_for(&mut self, item: &Item, owner: &str) -> Option<Item> {
        if self.contains(item) || self.items.iter().filter(|(_, o)| o == owner).count() < MAX_PER_OWNER {
            return None;
        }
        let at = self.items.iter().position(|(_, o)| o == owner)?;
        Some(self.items.remove(at).0)
    }

    /// Falso se já estava, se a bandeja está cheia ou se o dono já tem itens demais.
    pub fn add(&mut self, item: Item, owner: &str) -> bool {
        let owned = self.items.iter().filter(|(_, o)| o == owner).count();
        if self.items.len() >= MAX_ITEMS || owned >= MAX_PER_OWNER || self.items.iter().any(|(i, _)| *i == item) {
            return false;
        }
        self.items.push((item, owner.into()));
        true
    }

    /// Um nome sumiu do barramento (o do item ou o do dono): devolve os ids que saíram.
    pub fn owner_gone(&mut self, name: &str) -> Vec<String> {
        let gone = |(i, owner): &(Item, String)| i.service == name || owner == name;
        let ids = self.items.iter().filter(|e| gone(e)).map(|(i, _)| i.id()).collect();
        self.items.retain(|e| !gone(e));
        ids
    }

    pub fn ids(&self) -> Vec<String> {
        self.items.iter().map(|(i, _)| i.id()).collect()
    }
}

/// Segundos até perguntar de novo a um item que ainda não respondeu (um app lento no login, ou que se registra antes
/// de exportar o objeto); `None` depois de 5 tentativas.
pub fn retry_after(attempt: u32) -> Option<u32> {
    (attempt < 5).then(|| 1 << attempt)
}
