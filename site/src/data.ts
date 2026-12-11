export const links = {
  github: "https://github.com/elminson/vetted",
  crates: "https://crates.io/crates/vetted",
  pypi: "https://pypi.org/project/fastapi2vetted/",
  docs: "https://docs.rs/vetted",
  bench: "https://github.com/elminson/vetted/tree/main/bench",
  showcase: "https://github.com/elminson/vetted/tree/main/showcase/full-stack-fastapi-template",
  results: "https://github.com/elminson/vetted/blob/main/showcase/full-stack-fastapi-template/results.txt",
  tool: "https://github.com/elminson/vetted/tree/main/tools/fastapi2vetted",
  guide: "https://github.com/elminson/vetted/blob/main/AGENT_GUIDE.md",
  template: "https://github.com/fastapi/full-stack-fastapi-template",
};

export interface Row {
  label: string;
  fastapi: number;
  vetted: number;
}

export interface Bench {
  title: string;
  setup: string;
  source: string;
  sourceLabel: string;
  rows: Row[];
  memory: [number, number];
}

export const benches: Bench[] = [
  {
    title: "Reference app",
    setup: "One worker each, 64 connections, M4 Pro",
    source: links.bench,
    sourceLabel: "bench/run.sh",
    rows: [
      { label: "GET /items/{id}", fastapi: 14141, vetted: 144495 },
      { label: "POST /items", fastapi: 15971, vetted: 135106 },
      { label: "POST /items → 422", fastapi: 8971, vetted: 126529 },
    ],
    memory: [72, 5],
  },
  {
    title: "full-stack-fastapi-template, on Postgres",
    setup: "One worker each, 16 connections (8 for login), M4 Pro",
    source: links.results,
    sourceLabel: "results.txt",
    rows: [
      { label: "GET /users/me", fastapi: 1049, vetted: 14513 },
      { label: "GET /items/{id}", fastapi: 967, vetted: 7480 },
      { label: "GET /items/?limit=20", fastapi: 770, vetted: 4702 },
      { label: "POST /login/access-token", fastapi: 82, vetted: 86 },
    ],
    memory: [108, 10],
  },
];

export interface Step {
  name: string;
  command: string;
  output: string[];
  note: string;
}

export const steps: Step[] = [
  {
    name: "Generate",
    command: "fastapi2vetted app.main:app --out my-api",
    output: ["Wrote my-api: 23 routes, 19 structs, 0 enums."],
    note: "Routes, models, validation rules, auth and form bodies become Rust. Every handler starts as a stub.",
  },
  {
    name: "Serve",
    command: "fastapi2vetted serve app.main:app --project my-api",
    output: ["Building the Rust app...", "FastAPI answers routes that are not ported yet, on 127.0.0.1:52811."],
    note: "Rust answers first. Anything not ported yet is replayed to your FastAPI app, so nothing breaks while you move.",
  },
  {
    name: "Port",
    command: 'fastapi2vetted port app.main:app --project my-api --check "pytest"',
    output: [
      "[3/23] recover_password",
      "  attempt 1/3...",
      "  attempt 2/3...",
      "  ported",
      "Ported 23 of 23.",
      "The check passes with FastAPI off: the app runs entirely in Rust.",
    ],
    note: "Claude Code writes each handler from its Python original. A port stays only if your tests pass.",
  },
];

export const fmt = (n: number) => n.toLocaleString("en-US");
export const ratio = (row: Row) => row.vetted / row.fastapi;
