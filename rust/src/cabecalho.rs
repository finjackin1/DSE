//! Configuração de carga (IMAGE_LOAD_CONFIG_DIRECTORY64), que o Windows lê antes de o
//! programa começar. Substitui a padrão do CRT para mudar duas coisas:
//! o heap devolve ao Windows as páginas livres em vez de guardar 64 KB delas, e as DLLs
//! do sistema só são procuradas na System32, nunca ao lado do .exe.

#[repr(C)]
struct Config {
    tamanho: u32,
    _data_versao: [u32; 2],
    _bandeiras: [u32; 2],
    _secao_critica: u32,
    /// Bloco livre a partir deste tamanho pode ser devolvido...
    heap_bloco: u64,
    /// ...quando o total livre passa deste.
    heap_total: u64,
    _limites: [u64; 4],
    _heap_bandeiras: u32,
    _csd: u16,
    busca_de_dlls: u16,
    _lista: u64,
    /// O carregador sorteia aqui o valor que o /GS confere.
    cookie: *const u64,
    _resto: [u64; 28],
}

unsafe impl Sync for Config {}

unsafe extern "C" {
    static __security_cookie: u64;
}

#[used]
#[unsafe(no_mangle)]
static _load_config_used: Config = Config {
    tamanho: size_of::<Config>() as u32,
    _data_versao: [0; 2],
    _bandeiras: [0; 2],
    _secao_critica: 0,
    heap_bloco: 4096,
    heap_total: 4096,
    _limites: [0; 4],
    _heap_bandeiras: 0,
    _csd: 0,
    busca_de_dlls: 0x800, // LOAD_LIBRARY_SEARCH_SYSTEM32
    _lista: 0,
    cookie: &raw const __security_cookie,
    _resto: [0; 28],
};
