# Roadmap do rgrep

Corrigir as divergências encontradas na auditoria Ponytail e medir a melhoria da busca literal. As comparações de referência usam GNU grep 3.12 com `LC_ALL=C`.

## 1. Rodar a suíte de comparação na CI

Adicionar um job Linux que execute `cargo build --locked` e `python3 tests/compare_grep.py`. A suíte já tem 35 casos e `cargo test --locked` executa zero testes.

**Aceite.** Os 35 casos passam na CI e qualquer divergência de saída ou código de retorno faz o job falhar.

## 2. Corrigir a correspondência de linha inteira em `-Px`

Compilar o padrão original sem inserir texto antes ou depois dele. Usar as opções de ancoragem de início e fim do PCRE2. Como o builder atual não as expõe, verificar a integração de baixo nível antes de escolher a implementação.

**Aceite.** `(*UTF)a` e `(?x)a # comentário` selecionam apenas `a` em uma entrada com `a` e `ab`. O caso existente com `a|ab` continua selecionando `a` e `ab` e descartando `abc`.

## 3. Documentar a limitação com NUL em BRE e ERE

Explicar no README que, com o mecanismo atual da libc, o ponto não casa com NUL e um NUL literal em um padrão de arquivo é rejeitado. Registrar as duas divergências em testes que verifiquem o comportamento atual sem exigir igualdade com o GNU grep. Se a compatibilidade plena entrar no escopo, avaliar um mecanismo que aceite esses bytes e preserve as construções BRE e ERE já suportadas.

**Aceite.** O README e os testes cobrem a linha `a<NUL>b` com o padrão `a.b` e um padrão de arquivo que contém NUL literal. Se o mecanismo mudar, os dois casos passam a exigir paridade de saída e código de retorno.

## 4. Otimizar a busca literal em `-F`

Preparar um buscador de substring de tempo linear uma vez por padrão. Preservar a comparação por bytes, a regra ASCII de `-i`, o casamento de linha inteira em `-x` e o comportamento de padrões vazios.

**Aceite.** A suíte passa. No build otimizado, repetir três vezes o cenário da auditoria com uma linha de 2 milhões de letras `a` e um padrão de 32.768 letras `a` seguido de `b`. Registrar a mediana antes e depois na mesma máquina e confirmar código 1 e saída vazia. Na auditoria, as medianas foram 875 ms para o rgrep e 8 ms para o GNU grep.
