// The sample inputs, all from one folder, samples/workspace: web/build.mjs
// copies its files into sample-files.js. Here are only the sets made of
// them. The problems in the files are deliberate, each named in a comment.
import { FILES } from "./sample-files.js"
import { KNOWN } from "./files.js"

// A file of the folder by its path, as the Toolbox takes it: `name` is its
// file name unless given. Each set's names are distinct, as the Toolbox has
// no folders.
function file(path, name = path.split("/").pop()) {
  if (!(path in FILES)) throw new Error(`samples/workspace has no ${path}`)
  return { name, text: FILES[path] }
}

// The Toolbox's sets. The first three keep the file names they had before
// the sample became a folder.
export const SETS = {
  starter: {
    label: "Ontology, shapes, data and a query",
    files: [file("ontology/core.ttl", "ontology.ttl"), file("shapes/person.ttl", "shapes.ttl"), file("data/people.ttl", "data.ttl"), file("queries/friends.rq", "people.rq")],
  },
  datasets: {
    label: "Datasets (TriG, N-Quads and JSON-LD)",
    files: [file("ontology/core.ttl", "ontology.ttl"), file("data/graphs.trig"), file("data/hr.nq"), file("data/carol.jsonld")],
  },
  queries: {
    label: "Queries only",
    files: [file("queries/friends.rq", "people.rq"), file("queries/add-carol.ru")],
  },
  all: {
    label: "All formats",
    files: [
      "ontology/core.ttl",
      "ontology/legacy.rdf",
      "ontology/units.ofn",
      "ontology/equipment.owx",
      "ontology/sites.owl",
      "shapes/person.ttl",
      "shapes/rules.ttl",
      "data/people.ttl",
      "data/people.nt",
      "data/equipment.turtle",
      "data/graphs.trig",
      "data/hr.nq",
      "data/carol.jsonld",
      "prefixes.ttl",
      "queries/people.rq",
      "queries/anyone-idle.rq",
      "queries/org-chart.rq",
      "queries/alice.sparql",
      "queries/per-year.rq",
      "queries/move-to-acme.ru",
    ].map((p) => file(p)),
  },
}

// The Editor's starting workspace: the folder's files that importing the
// folder takes.
export const WORKSPACE = Object.entries(FILES)
  .filter(([path]) => KNOWN.test(path))
  .map(([path, text]) => ({ path, text }))
