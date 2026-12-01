# rgrep

Reconstrução didática do GNU grep em Rust para Linux e WSL. Busca em arquivos ou na entrada padrão com padrões literais e expressões regulares BRE, ERE ou PCRE.

## Instalar pelo GitHub

Você precisa do Rust com Cargo e de um compilador C. No Ubuntu ou WSL, instale o compilador com `sudo apt install build-essential`. Se ainda precisar do Rust, siga as instruções do [rustup](https://rustup.rs/).

Com acesso ao repositório no GitHub, instale com:

```bash
cargo install --locked --git https://github.com/ruben-acevedo/rgrep.git
```

O Cargo instala o executável em `~/.cargo/bin` por padrão. Se o Bash do WSL ainda não encontrar o comando após uma instalação do Rust via rustup, abra outro terminal ou rode `. "$HOME/.cargo/env"`.

Se você já tem uma cópia local do projeto, também pode instalar da raiz dessa cópia:

```bash
cargo install --locked --path .
```

## Usar

```bash
rgrep --help
rgrep -n '^ID=' /etc/os-release
printf 'a+b\naaab\n' | rgrep -nE 'a+b'
```

O código de saída é `0` quando há seleção, `1` quando nenhuma linha é selecionada e `2` em caso de erro. Esta versão cobre as opções listadas em `--help`. A busca usa regras de caixa ASCII e trata a entrada como texto. Recursão, contexto e cores ficam fora desta versão.

## Explorar o código

- [src/main.rs](src/main.rs) recebe as opções, lê cada linha e escreve a saída.
- [src/matcher.rs](src/matcher.rs) reúne busca literal, regex POSIX e PCRE2.
- [tests/compare_grep.py](tests/compare_grep.py) compara saída e status com o GNU grep local. Para rodar da raiz do projeto, use `cargo build && python3 tests/compare_grep.py`.
