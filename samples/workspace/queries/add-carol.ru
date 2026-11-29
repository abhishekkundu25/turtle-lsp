# A SPARQL update: it adds Carol. Updates are checked and formatted here,
# not run.

PREFIX ex: <https://toolbox.example.org/def/>
PREFIX id: <https://toolbox.example.org/id/>
insert data { id:carol a ex:Person ; ex:name "Carol" }
