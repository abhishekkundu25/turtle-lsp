//! The kinds of entity that the specifications make disjoint, which the
//! `incompatible-entity-types` check reads, and which each source's
//! [`Curated`](super::facts::Curated) summary keeps as a bit set so that a
//! change in another document can be told apart from one that changes nothing.
//!
//! Three groups, and within a group no two kinds may share an IRI:
//!
//! - SKOS: a concept, a concept scheme and a collection (S9 makes concept
//!   and scheme disjoint, S37 a collection and either).
//! - OWL 2 DL §5.8.2: an object property, a datatype property and an
//!   annotation property.
//! - OWL 2 DL §5.8.2: a class (`owl:Class`) and a datatype (`rdfs:Datatype`).
//!
//! Everything else may share an IRI: punning (a class and an individual, a
//! concept and a class), and `owl:NamedIndividual` with any SKOS type.

use crate::syntax::Iri;
use rustc_hash::FxHashMap;
use std::sync::OnceLock;

/// One kind of entity, as a position in a bit set ([`EntityKind::bit`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EntityKind {
    Concept,
    Scheme,
    Collection,
    ObjectProperty,
    DatatypeProperty,
    AnnotationProperty,
    Class,
    Datatype,
}

impl EntityKind {
    /// Every kind, in bit order.
    pub(crate) const ALL: [EntityKind; 8] = [
        EntityKind::Concept,
        EntityKind::Scheme,
        EntityKind::Collection,
        EntityKind::ObjectProperty,
        EntityKind::DatatypeProperty,
        EntityKind::AnnotationProperty,
        EntityKind::Class,
        EntityKind::Datatype,
    ];

    /// The kind's bit in a set of kinds.
    pub(crate) fn bit(self) -> u8 {
        1 << self as u8
    }

    /// The type that states the kind, as a message writes it.
    pub(crate) fn type_name(self) -> &'static str {
        match self {
            EntityKind::Concept => "skos:Concept",
            EntityKind::Scheme => "skos:ConceptScheme",
            EntityKind::Collection => "skos:Collection",
            EntityKind::ObjectProperty => "owl:ObjectProperty",
            EntityKind::DatatypeProperty => "owl:DatatypeProperty",
            EntityKind::AnnotationProperty => "owl:AnnotationProperty",
            EntityKind::Class => "owl:Class",
            EntityKind::Datatype => "rdfs:Datatype",
        }
    }
}

/// A set of kinds that are pairwise disjoint, and the specification that
/// says so.
pub(crate) struct Group {
    pub(crate) kinds: u8,
    pub(crate) source: &'static str,
}

const fn bits(kinds: &[EntityKind]) -> u8 {
    let mut set = 0;
    let mut i = 0;
    while i < kinds.len() {
        set |= 1 << kinds[i] as u8;
        i += 1;
    }
    set
}

pub(crate) const GROUPS: [Group; 3] = [
    Group {
        kinds: bits(&[
            EntityKind::Concept,
            EntityKind::Scheme,
            EntityKind::Collection,
        ]),
        source: "SKOS",
    },
    Group {
        kinds: bits(&[
            EntityKind::ObjectProperty,
            EntityKind::DatatypeProperty,
            EntityKind::AnnotationProperty,
        ]),
        source: "OWL 2 DL",
    },
    Group {
        kinds: bits(&[EntityKind::Class, EntityKind::Datatype]),
        source: "OWL 2 DL",
    },
];

fn table() -> &'static FxHashMap<Iri, EntityKind> {
    static T: OnceLock<FxHashMap<Iri, EntityKind>> = OnceLock::new();
    T.get_or_init(|| {
        let skos = |l: &str| format!("http://www.w3.org/2004/02/skos/core#{l}");
        let owl = |l: &str| format!("http://www.w3.org/2002/07/owl#{l}");
        // The OWL 2 RDF mapping makes these subclasses of owl:ObjectProperty.
        let object_properties = [
            "ObjectProperty",
            "TransitiveProperty",
            "SymmetricProperty",
            "AsymmetricProperty",
            "ReflexiveProperty",
            "IrreflexiveProperty",
            "InverseFunctionalProperty",
        ];
        let mut all: Vec<(String, EntityKind)> = vec![
            (skos("Concept"), EntityKind::Concept),
            (skos("ConceptScheme"), EntityKind::Scheme),
            (skos("Collection"), EntityKind::Collection),
            (skos("OrderedCollection"), EntityKind::Collection),
            (owl("DatatypeProperty"), EntityKind::DatatypeProperty),
            (owl("AnnotationProperty"), EntityKind::AnnotationProperty),
            (owl("Class"), EntityKind::Class),
            (
                "http://www.w3.org/2000/01/rdf-schema#Datatype".to_string(),
                EntityKind::Datatype,
            ),
        ];
        all.extend(
            object_properties
                .iter()
                .map(|l| (owl(l), EntityKind::ObjectProperty)),
        );
        all.into_iter()
            .map(|(iri, kind)| (Iri::intern(&iri), kind))
            .collect()
    })
}

/// The kind of entity that typing something `ty` makes it, if it is one of
/// those the specifications make disjoint.
pub(crate) fn kind_of(ty: Iri) -> Option<EntityKind> {
    table().get(&ty).copied()
}

/// The set of kinds `types` state.
pub(crate) fn kinds_of(types: &[Iri]) -> u8 {
    types
        .iter()
        .filter_map(|t| kind_of(*t))
        .fold(0, |set, kind| set | kind.bit())
}

/// Of the set of kinds `kinds`, those that are disjoint from another kind of
/// the set: none when nothing clashes.
pub(crate) fn clashing(kinds: u8) -> u8 {
    GROUPS
        .iter()
        .map(|g| kinds & g.kinds)
        .filter(|present| present.count_ones() >= 2)
        .fold(0, |set, present| set | present)
}

/// The kinds of a set, in bit order.
pub(crate) fn kinds_in(set: u8) -> impl Iterator<Item = EntityKind> {
    EntityKind::ALL
        .into_iter()
        .filter(move |k| set & k.bit() != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use EntityKind::*;

    fn set(kinds: &[EntityKind]) -> u8 {
        bits(kinds)
    }

    #[test]
    fn two_kinds_of_a_group_clash_and_nothing_else_does() {
        let clash = |a: EntityKind, b: EntityKind| clashing(a.bit() | b.bit());
        // SKOS S9 and S37.
        assert_eq!(clash(Concept, Scheme), set(&[Concept, Scheme]));
        assert_eq!(clash(Collection, Concept), set(&[Concept, Collection]));
        assert_eq!(clash(Collection, Scheme), set(&[Scheme, Collection]));
        // OWL 2 DL 5.8.2: the three kinds of property.
        assert_eq!(
            clash(ObjectProperty, DatatypeProperty),
            set(&[ObjectProperty, DatatypeProperty])
        );
        assert_eq!(
            clash(ObjectProperty, AnnotationProperty),
            set(&[ObjectProperty, AnnotationProperty])
        );
        assert_eq!(
            clash(DatatypeProperty, AnnotationProperty),
            set(&[DatatypeProperty, AnnotationProperty])
        );
        // And a class with a datatype.
        assert_eq!(clash(Class, Datatype), set(&[Class, Datatype]));
        // Across groups, and one kind alone: no clash.
        for (a, b) in [
            (Concept, Class),
            (Concept, ObjectProperty),
            (Scheme, Datatype),
            (Class, ObjectProperty),
            (Collection, AnnotationProperty),
        ] {
            assert_eq!(clash(a, b), 0, "{a:?} {b:?}");
        }
        for k in EntityKind::ALL {
            assert_eq!(clashing(k.bit()), 0, "{k:?}");
        }
        assert_eq!(clashing(0), 0);
    }

    #[test]
    fn a_clash_in_one_group_does_not_drag_in_the_other_kinds() {
        let all = set(&[Concept, Scheme, Class]);
        assert_eq!(clashing(all), set(&[Concept, Scheme]));
        let two = set(&[Concept, Scheme, ObjectProperty, AnnotationProperty]);
        assert_eq!(
            clashing(two),
            set(&[Concept, Scheme, ObjectProperty, AnnotationProperty])
        );
    }

    #[test]
    fn each_kind_has_its_own_bit_and_each_group_its_own_kinds() {
        let mut seen = 0u8;
        for k in EntityKind::ALL {
            assert_eq!(k.bit().count_ones(), 1);
            assert_eq!(seen & k.bit(), 0, "{k:?}");
            seen |= k.bit();
        }
        assert_eq!(seen, u8::MAX);
        let in_groups: Vec<u8> = GROUPS.iter().map(|g| g.kinds).collect();
        assert_eq!(in_groups.iter().fold(0, |a, b| a | b), u8::MAX);
        assert_eq!(in_groups.iter().map(|g| g.count_ones()).sum::<u32>(), 8);
    }

    #[test]
    fn the_types_of_each_kind_and_the_subtypes_of_object_property() {
        let owl = |l: &str| Iri::intern(&format!("http://www.w3.org/2002/07/owl#{l}"));
        let skos = |l: &str| Iri::intern(&format!("http://www.w3.org/2004/02/skos/core#{l}"));
        let rdfs = |l: &str| Iri::intern(&format!("http://www.w3.org/2000/01/rdf-schema#{l}"));
        for (ty, kind) in [
            (skos("Concept"), Concept),
            (skos("ConceptScheme"), Scheme),
            (skos("Collection"), Collection),
            (skos("OrderedCollection"), Collection),
            (owl("ObjectProperty"), ObjectProperty),
            (owl("TransitiveProperty"), ObjectProperty),
            (owl("SymmetricProperty"), ObjectProperty),
            (owl("AsymmetricProperty"), ObjectProperty),
            (owl("ReflexiveProperty"), ObjectProperty),
            (owl("IrreflexiveProperty"), ObjectProperty),
            (owl("InverseFunctionalProperty"), ObjectProperty),
            (owl("DatatypeProperty"), DatatypeProperty),
            (owl("AnnotationProperty"), AnnotationProperty),
            (owl("Class"), Class),
            (rdfs("Datatype"), Datatype),
        ] {
            assert_eq!(kind_of(ty), Some(kind), "{ty}");
        }
        // Not kinds the specifications make disjoint: they pun, or are
        // not entities of these groups.
        for ty in [
            owl("NamedIndividual"),
            owl("FunctionalProperty"),
            owl("Ontology"),
            rdfs("Class"),
            Iri::intern("http://www.w3.org/1999/02/22-rdf-syntax-ns#Property"),
            Iri::intern("http://example.org/Thing"),
        ] {
            assert_eq!(kind_of(ty), None, "{ty}");
        }
    }

    #[test]
    fn kinds_of_collects_the_kinds_of_the_types_and_kinds_in_lists_them_in_order() {
        let owl = |l: &str| Iri::intern(&format!("http://www.w3.org/2002/07/owl#{l}"));
        let thing = Iri::intern("http://example.org/Thing");
        let got = kinds_of(&[
            owl("Class"),
            thing,
            owl("TransitiveProperty"),
            owl("ObjectProperty"),
        ]);
        assert_eq!(got, set(&[ObjectProperty, Class]));
        assert_eq!(kinds_in(got).collect::<Vec<_>>(), [ObjectProperty, Class]);
        assert_eq!(kinds_of(&[]), 0);
    }
}
