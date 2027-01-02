//! A lógica do app Telas (swaydesk-displays), sem GTK: as saídas que o Sway informa ([`outputs`]), a
//! configuração de cada uma e os comandos que a aplicam ([`config`]), os perfis por conjunto de monitores
//! ([`profiles`]), a geometria do arrastar ([`geometry`]), o que o serviço faz a cada mudança ([`plan`]) e o
//! arquivo que o Sway lê no login ([`conf`]), e as linhas `output` do usuário que vencem tudo isso ([`local`]), e a tampa sem perfil ([`lid`]).
pub mod conf;
pub mod config;
pub mod evacuate;
pub mod geometry;
pub mod lid;
pub mod local;
pub mod outputs;
pub mod pending;
pub mod plan;
pub mod profiles;
pub mod resume;
