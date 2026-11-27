# jouleon-library – agent notes

Owner role: `library-io` · Full instructions: [docs/agents/implementation/library-io.md](../../docs/agents/implementation/library-io.md)

- Component data mapped to `jouleon-core` parameter structs. No physics, no interpolation here.
- Never invent datasheet values for real part numbers. Every record has a source; example parts are `example-*`.
- Curves are stored as sampled tables with units and test conditions.

Repository-wide rules: [AGENTS.md](../../AGENTS.md).
