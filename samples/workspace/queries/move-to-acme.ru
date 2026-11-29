# A SPARQL update: whoever works for a person works for ACME instead.
# Updates are checked and formatted here, not run.

PREFIX ex: <https://toolbox.example.org/def/>
PREFIX id: <https://toolbox.example.org/id/>

DELETE { ?p ex:worksFor id:alice }
INSERT { ?p ex:worksFor id:acme }
WHERE { ?p ex:worksFor id:alice }
