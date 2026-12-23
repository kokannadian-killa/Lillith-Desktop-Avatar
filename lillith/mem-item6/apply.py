import sys,shutil
root=sys.argv[1]
shutil.copy('/workspace/lillith/mem-item6/llm_extract.rs',root+'/crates/lillith-mind/src/llm_extract.rs')
def ed(p,o,n):
    s=open(p).read(); assert s.count(o)==1,(p,o); open(p,'w').write(s.replace(o,n))
ed(root+'/crates/lillith-mind/src/lib.rs','pub mod llm;\n','pub mod llm;\npub mod llm_extract;\n')
C=root+'/crates/lillith-core/src/config.rs'
ed(C,'''    /// Proactive lines per hour at most.
    pub proactive_max_per_hour: u32,
}''','''    /// Proactive lines per hour at most.
    pub proactive_max_per_hour: u32,
    /// After each reply, also ask the local model (loopback `[chat]`
    /// endpoint only) which facts Ko's message states; the rule-based
    /// extractor always runs and is the fallback. Off by default: it costs
    /// up to 4 s of model time after a reply.
    pub llm_extract: bool,
}''')
ed(C,'''            proactive_max_per_hour: 2,
        }''','''            proactive_max_per_hour: 2,
            llm_extract: false,
        }''')
H=root+'/crates/lillith-mind/src/chat.rs'
ed(H,'''    memory: Option<lillith_memory::Brain>,
''','''    memory: Option<lillith_memory::Brain>,
    /// `[memory] llm_extract`: model facts prepared before each memory write.
    llm_facts: Option<crate::llm_extract::LlmFacts>,
''')
ed(H,'''            memory: None,
''','''            memory: None,
            llm_facts: None,
''')
ed(H,'''        self.memory = None;
        if cfg.enabled {
            match lillith_memory::Brain::open(cfg) {
                Ok(b) if b.is_enabled() => self.memory = Some(b),''','''        self.memory = None;
        self.llm_facts = None;
        if cfg.enabled {
            match lillith_memory::Brain::open(cfg) {
                Ok(b) if b.is_enabled() && cfg.llm_extract => {
                    let f = crate::llm_extract::LlmFacts::default();
                    self.memory = Some(b.with_extractor(Box::new(f.clone())));
                    self.llm_facts = Some(f);
                }
                Ok(b) if b.is_enabled() => self.memory = Some(b),''')
ed(H,'''                if let Some(b) = &self.memory {
                    b.observe_interaction(user, &reply, &lillith_memory::Ctx::now());
                }
                // A reply may propose a skill''','''                // `[memory] llm_extract`: ask the local model first (bounded,
                // chat's side of the model lock), never inside the DB write.
                if let (Some(f), Some(client), true) =
                    (&self.llm_facts, &self.client, self.memory.is_some())
                {
                    let _llm = take_llm_gate(self.llm_gate.clone()).await;
                    f.prepare(client, user).await;
                }
                if let Some(b) = &self.memory {
                    b.observe_interaction(user, &reply, &lillith_memory::Ctx::now());
                }
                // A reply may propose a skill''')
D=root+'/docs/MEMORY.md'
ed(D,'''- LLM-assisted extraction: `Extractor` trait hook exists; the default is the
  rule-based extractor.''','''- LLM-assisted extraction (built 2026-11-15, opt-in): `[memory] llm_extract
  = true` makes chat ask the local model (loopback `[chat]` endpoint only,
  ≤ 4 s, ≤ 160 tokens, Ko's message only, short first-person messages
  only) for JSON-line facts before the memory write
  (`crates/lillith-mind/src/llm_extract.rs`). Every value must be Ko's own
  words; persona / instruction / safeword words are dropped. The
  rule-based extractor always runs and is the fallback for any failure.
  Off by default (it adds model time after each reply); Ko decides.''')
print("item6 applied")
