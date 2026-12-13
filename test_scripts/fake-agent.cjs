#!/usr/bin/env node
// A stand-in for the assistant's program (agent/dist/src/main.js) in tests of the application: it answers
// `tools`, `catalog` and `test` with short fixed lists and runs nothing else. No model, no network, no conversation.
const command = process.argv[2];
// A test counts the runs: one line for each, where it says.
if (process.env.FAKE_AGENT_LOG) require("fs").appendFileSync(process.env.FAKE_AGENT_LOG, process.argv.slice(2).join(" ") + "\n");
if (command === "tools") {
  console.log(JSON.stringify({ tools: [
    { name: "read_node", group: "The tree", description: "Reads a node. Its notes and counts.", changes: false },
    { name: "rename_node", group: "The tree", description: "Renames a node. Asks first.", changes: true },
    { name: "search_mailbox", group: "The mailbox", description: "Searches the mailbox.", changes: false },
    { name: "send_email", group: "The mailbox", description: "Sends a draft. Asks every time.", changes: true },
  ] }));
} else if (command === "catalog") {
  // A provider is set up when its key is in the environment (the tool passes its settings file on).
  const key = process.env.OPENAI_API_KEY;
  console.log(JSON.stringify({ providers: [
    { id: "openai", name: "OpenAI", group: "standard", configured: Boolean(key), problem: null, note: null,
      fields: [{ key: "OPENAI_API_KEY", label: "API key", secret: true, required: true, hint: "sk-…" }, { key: "OPENAI_BASE_URL", label: "Address", secret: false, required: false, hint: null }],
      models: key ? [{ id: "gpt-small", name: "GPT Small" }, { id: "gpt-large", name: "GPT Large" }] : [] },
    { id: "ollama", name: "Ollama", group: "standard", configured: true, problem: "The server at 127.0.0.1:11434 does not answer.", note: "A local server.",
      fields: [{ key: "OLLAMA_HOST", label: "Address", secret: false, required: true, hint: "http://127.0.0.1:11434" }], models: [] },
    { id: "groq", name: "Groq", group: "more", configured: false, problem: null, note: null, fields: [{ key: "GROQ_API_KEY", label: "API key", secret: true, required: true, hint: null }],
      // As the real program does: a provider it knows lists its models also when it is not set up.
      models: [{ id: "groq-one", name: "Groq One" }] },
    { id: "vertex", name: "Vertex", group: "other", configured: false, problem: null, note: "Set up with gcloud, outside the app.", fields: [], models: [] },
  ] }));
} else if (command === "test") {
  const ok = process.argv[4] !== "gpt-large";
  console.log(JSON.stringify({ ok, message: ok ? "pong" : "The model refused the key.", ms: 12 }));
} else {
  console.log(JSON.stringify({ type: "fatal", message: `the stand-in has no "${command}"` }));
  process.exit(1);
}
