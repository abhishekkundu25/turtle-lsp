package io.github.abhishekkundu25.turtlelsp;

import com.intellij.codeInsight.codeVision.ui.model.ClickableTextCodeVisionEntry;
import com.intellij.codeInsight.intention.IntentionAction;
import com.intellij.codeInsight.lookup.LookupElement;
import com.intellij.codeInsight.navigation.actions.GotoDeclarationAction;
import com.intellij.ide.structureView.StructureViewBuilder;
import com.intellij.ide.structureView.TreeBasedStructureViewBuilder;
import com.intellij.lang.LanguageStructureViewBuilder;
import com.intellij.openapi.actionSystem.CommonDataKeys;
import com.intellij.openapi.actionSystem.DataContext;
import com.intellij.openapi.actionSystem.impl.SimpleDataContext;
import com.intellij.openapi.command.WriteCommandAction;
import com.intellij.openapi.editor.highlighter.HighlighterIterator;
import com.intellij.openapi.editor.markup.TextAttributes;
import com.intellij.openapi.fileEditor.FileEditorManager;
import com.intellij.openapi.module.ModuleType;
import com.intellij.openapi.vfs.LocalFileSystem;
import com.intellij.openapi.vfs.VirtualFile;
import com.intellij.psi.PsiDocumentManager;
import com.intellij.psi.PsiElement;
import com.intellij.psi.PsiFile;
import com.intellij.psi.codeStyle.CodeStyleManager;
import com.intellij.codeInsight.daemon.impl.HighlightInfo;
import com.intellij.testFramework.PlatformTestUtil;
import com.intellij.testFramework.PsiTestUtil;
import com.intellij.testFramework.UsefulTestCase;
import com.intellij.testFramework.fixtures.CodeInsightTestFixture;
import com.intellij.testFramework.fixtures.IdeaProjectTestFixture;
import com.intellij.testFramework.fixtures.IdeaTestFixtureFactory;
import com.intellij.testFramework.fixtures.TestFixtureBuilder;
import com.intellij.testFramework.fixtures.impl.TempDirTestFixtureImpl;
import com.redhat.devtools.lsp4ij.LSPFileSupport;
import com.redhat.devtools.lsp4ij.LSPIJUtils;
import com.redhat.devtools.lsp4ij.LanguageServerItem;
import com.redhat.devtools.lsp4ij.LanguageServiceAccessor;
import com.redhat.devtools.lsp4ij.client.features.LSPCodeLensFeature;
import com.redhat.devtools.lsp4ij.commands.CommandExecutor;
import com.redhat.devtools.lsp4ij.commands.LSPCommandContext;
import com.redhat.devtools.lsp4ij.features.codeLens.CodeLensData;
import com.redhat.devtools.lsp4ij.features.codeLens.LSPCodeLensProvider;
import com.redhat.devtools.lsp4ij.features.documentation.LSPDocumentationTargetProvider;
import com.redhat.devtools.lsp4ij.features.rename.LSPRenameHandler;
import com.sun.net.httpserver.HttpServer;
import java.awt.Color;
import java.awt.event.MouseEvent;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.CancellationException;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionException;
import java.util.function.BooleanSupplier;
import java.util.function.Supplier;
import org.eclipse.lsp4j.CodeLens;
import org.eclipse.lsp4j.CodeLensParams;
import org.eclipse.lsp4j.FoldingRangeRequestParams;
import org.eclipse.lsp4j.InlayHintParams;
import org.eclipse.lsp4j.Position;
import org.eclipse.lsp4j.Range;
import org.eclipse.lsp4j.ReferenceContext;
import org.eclipse.lsp4j.ReferenceParams;
import org.eclipse.lsp4j.RenameParams;
import org.eclipse.lsp4j.TextDocumentIdentifier;
import org.eclipse.lsp4j.WorkspaceEdit;
import org.jetbrains.plugins.textmate.TextMateFileType;

/**
 * End-to-end IDE tests for every mapped file kind and LSP4IJ feature:
 * TextMate highlighting, diagnostics, hover, go to definition, references,
 * reference lenses, rename, outline, formatting, folding, completion,
 * quick fixes (including fetch-import), Run query lens, inlay hints, and
 * {@code turtle-lsp.json}.
 */
public class IdeFeaturesTest extends UsefulTestCase {
    private CodeInsightTestFixture fixture;

    @Override
    protected void setUp() throws Exception {
        super.setUp();
        TestFixtureBuilder<IdeaProjectTestFixture> builder =
                IdeaTestFixtureFactory.getFixtureFactory().createFixtureBuilder(getName());
        fixture = IdeaTestFixtureFactory.getFixtureFactory()
                .createCodeInsightFixture(builder.getFixture(), new TempDirTestFixtureImpl());
        fixture.setUp();
        String server = System.getProperty("turtle.lsp.test.server");
        assertTrue("build the server first (cargo build --release): " + server, Files.isRegularFile(Path.of(server)));
        TurtleLspSettings.getInstance().getState().serverPath = server;
    }

    @Override
    protected void tearDown() throws Exception {
        try {
            TurtleLspSettings.getInstance().getState().serverPath = "";
            fixture.tearDown();
        } catch (Throwable e) {
            addSuppressedException(e);
        } finally {
            super.tearDown();
        }
    }

    private static <T> T await(CompletableFuture<T> future) {
        long end = System.nanoTime() + 30_000_000_000L;
        while (!future.isDone()) {
            assertTrue("no answer in 30 s", System.nanoTime() < end);
            PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
            sleep(50);
        }
        return future.join();
    }

    private static <T> T awaitRetryCancel(Supplier<CompletableFuture<T>> call) {
        for (int i = 0; i < 10; i++) {
            try {
                return await(call.get());
            } catch (CompletionException | CancellationException e) {
                if (e instanceof CompletionException ce && !(ce.getCause() instanceof CancellationException)) {
                    throw ce;
                }
                PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
                sleep(200);
            }
        }
        return await(call.get());
    }

    private static boolean waitUntil(BooleanSupplier cond, long timeoutMs) {
        long end = System.nanoTime() + timeoutMs * 1_000_000L;
        while (System.nanoTime() < end) {
            PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
            if (cond.getAsBoolean()) return true;
            sleep(100);
        }
        return cond.getAsBoolean();
    }

    private static void sleep(long ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException e) {
            throw new RuntimeException(e);
        }
    }

    private LanguageServerItem openAndConnect(PsiFile file) {
        fixture.openFileInEditor(file.getVirtualFile());
        var servers = await(LanguageServiceAccessor.getInstance(fixture.getProject())
                .getLanguageServers(file, f -> true, f -> true));
        assertEquals("expected 1 server for " + file.getName(), 1, servers.size());
        return servers.get(0);
    }

    /**
     * All 12 mapped file kinds: TextMate highlighting, editor diagnostics,
     * hover, go to definition, outline, folding, inlay hints, code lenses,
     * formatting, and completion.
     */
    public void testAllMappedFileKindsWorkEndToEnd() {
        PsiFile base = fixture.addFileToProject("base.ttl",
                "@prefix ex: <http://example.org/> .\n"
                        + "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n"
                        + "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n"
                        + "ex:Thing1 a owl:Class ; rdfs:label \"Thing One\" .\n"
                        + "ex:P999 a owl:ObjectProperty ; rdfs:label \"connects\" .\n");
        LanguageServerItem ls = openAndConnect(base);

        record Case(
                String name,
                String content,
                String badContent,
                String unfmtContent,
                String compContent,
                boolean expectFold,
                boolean expectInlay,
                boolean expectLens) {}

        List<Case> cases = List.of(
                new Case("m.ttl",
                        "@prefix ex: <http://example.org/> .\nex:i1 a ex:Thing1 ;\n    ex:P999 ex:i2 .\n",
                        "nope:a nope:b nope:c .\n",
                        "@prefix ex: <http://example.org/> .\nex:a   ex:p   ex:b;ex:q ex:c.\n",
                        "@prefix ex: <http://example.org/> .\nex:i1 a ex:Th<caret> .\n",
                        true, true, true),
                new Case("m.trig",
                        "@prefix ex: <http://example.org/> .\nex:g {\n  ex:i1 a ex:Thing1 ;\n    ex:P999 ex:i2 .\n}\n",
                        "nope:g { nope:a nope:b nope:c . }\n",
                        "@prefix ex: <http://example.org/> .\nex:g{ex:a   ex:p   ex:b.}\n",
                        "@prefix ex: <http://example.org/> .\nex:g { ex:i1 a ex:Th<caret> . }\n",
                        true, true, true),
                new Case("m.nt",
                        "<http://example.org/i1> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://example.org/Thing1> .\n",
                        "<http://example.org/i1> <http://example.org/p> .\n",
                        "<http://example.org/i1>   <http://example.org/p>   <http://example.org/i2>.\n",
                        null,
                        false, true, true),
                new Case("m.nq",
                        "<http://example.org/i1> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://example.org/Thing1> <http://example.org/g> .\n",
                        "<http://example.org/i1> <http://example.org/p> .\n",
                        "<http://example.org/i1>   <http://example.org/p>   <http://example.org/i2>   <http://example.org/g>.\n",
                        null,
                        false, true, true),
                new Case("m.jsonld",
                        "{\n  \"@context\": { \"ex\": \"http://example.org/\" },\n  \"@id\": \"ex:i1\",\n  \"@type\": \"ex:Thing1\"\n}\n",
                        "{ \"@id\": }\n",
                        "{\"@context\":{\"ex\":\"http://example.org/\"},\"@id\":\"ex:i1\"}\n",
                        "{\n  \"@context\": { \"ex\": \"http://example.org/\" },\n  \"@id\": \"ex:i1\",\n  \"@type\": \"ex:<caret>\"\n}\n",
                        true, true, true),
                new Case("m.ofn",
                        "Prefix(ex:=<http://example.org/>)\nOntology(<http://example.org/o>\n  ClassAssertion(ex:Thing1 ex:i1)\n  ObjectPropertyAssertion(ex:P999 ex:i1 ex:i2)\n)\n",
                        "Prefix(ex:=<http://example.org/>)\nOntology(<http://example.org/o>\n  ClassAssertion(nope:C ex:i1)\n)\n",
                        null,
                        "Prefix(ex:=<http://example.org/>)\nOntology(<http://example.org/o>\n  ClassAssertion(ex:<caret> ex:i1)\n)\n",
                        false, true, true),
                new Case("m.rdf",
                        "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\">\n  <ex:Thing1 rdf:about=\"http://example.org/i1\">\n    <ex:P999 rdf:resource=\"http://example.org/i2\"/>\n  </ex:Thing1>\n</rdf:RDF>\n",
                        "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description\n",
                        null,
                        "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\">\n  <ex:<caret> rdf:about=\"http://example.org/i1\"/>\n</rdf:RDF>\n",
                        true, false, true),
                new Case("m.owl",
                        "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\">\n  <ex:Thing1 rdf:about=\"http://example.org/i1\">\n    <ex:P999 rdf:resource=\"http://example.org/i2\"/>\n  </ex:Thing1>\n</rdf:RDF>\n",
                        "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description\n",
                        null,
                        "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\">\n  <ex:<caret> rdf:about=\"http://example.org/i1\"/>\n</rdf:RDF>\n",
                        true, false, true),
                new Case("m.owx",
                        "<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\">\n  <Prefix name=\"ex\" IRI=\"http://example.org/\"/>\n  <ClassAssertion>\n    <Class abbreviatedIRI=\"ex:Thing1\"/>\n    <NamedIndividual abbreviatedIRI=\"ex:i1\"/>\n  </ClassAssertion>\n</Ontology>\n",
                        "<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\"><ClassAssertion><Class abbreviatedIRI=\"nope:C\"/></ClassAssertion></Ontology>\n",
                        null,
                        "<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\">\n  <Prefix name=\"ex\" IRI=\"http://example.org/\"/>\n  <ClassAssertion>\n    <Class abbreviatedIRI=\"ex:<caret>\"/>\n    <NamedIndividual abbreviatedIRI=\"ex:i1\"/>\n  </ClassAssertion>\n</Ontology>\n",
                        true, true, true),
                new Case("m.rq",
                        "PREFIX ex: <http://example.org/>\nSELECT ?s WHERE {\n  ?s a ex:Thing1 ;\n     ex:P999 ?o .\n}\n",
                        "SELECT ?s WHERE { ?s ?p }\n",
                        "PREFIX ex: <http://example.org/>\nselect ?s where{?s a ex:Thing1.}\n",
                        "PREFIX ex: <http://example.org/>\nSELECT ?s WHERE { ?s a ex:<caret> }\n",
                        true, true, true),
                new Case("m.sparql",
                        "PREFIX ex: <http://example.org/>\nSELECT ?s WHERE {\n  ?s a ex:Thing1 .\n}\n",
                        "SELECT ?s WHERE { ?s ?p }\n",
                        "PREFIX ex: <http://example.org/>\nselect ?s where{?s a ex:Thing1.}\n",
                        "PREFIX ex: <http://example.org/>\nSELECT ?s WHERE { ?s a ex:<caret> }\n",
                        true, true, true),
                new Case("m.ru",
                        "PREFIX ex: <http://example.org/>\nINSERT DATA {\n  ex:i1 a ex:Thing1 .\n}\n",
                        "INSERT DATA { nope:a nope:b }\n",
                        "PREFIX ex: <http://example.org/>\ninsert data{ex:i1 a ex:Thing1.}\n",
                        "PREFIX ex: <http://example.org/>\nINSERT DATA { ex:i1 a ex:<caret> . }\n",
                        true, true, false));

        var hoverProvider = new LSPDocumentationTargetProvider();
        for (Case c : cases) {
            PsiFile f = fixture.addFileToProject(c.name, c.content);
            assertEquals("TextMate file type for " + c.name, TextMateFileType.INSTANCE, f.getFileType());
            openAndConnect(f);

            // TextMate highlighter colours at least one token (or underlines IRIs on nt/nq)
            Set<Color> fgColors = new HashSet<>();
            boolean styledToken = false;
            HighlighterIterator it = fixture.getEditor().getHighlighter().createIterator(0);
            while (!it.atEnd()) {
                TextAttributes attrs = it.getTextAttributes();
                if (attrs != null) {
                    if (attrs.getForegroundColor() != null) fgColors.add(attrs.getForegroundColor());
                    if (attrs.getForegroundColor() != null || attrs.getEffectType() != null) styledToken = true;
                }
                it.advance();
            }
            assertTrue("expected styled tokens in " + c.name, styledToken);

            String uri = ls.getClientFeatures().toString(f.getVirtualFile());
            int off = c.content.indexOf("Thing1") + 2;

            // Hover
            var hovers = hoverProvider.getHoverTargets(f, off);
            assertFalse("expected hover for " + c.name, hovers.isEmpty());
            assertTrue("hover should mention rdfs:label for " + c.name, hovers.get(0).getHtml().contains("Thing One"));

            // Go to definition
            fixture.getEditor().getCaretModel().moveToOffset(off);
            PsiElement def = GotoDeclarationAction.findTargetElement(fixture.getProject(), fixture.getEditor(), off);
            assertNotNull("expected definition for " + c.name, def);
            assertEquals("definition file for " + c.name, "base.ttl", def.getContainingFile().getName());

            // Outline / Structure View
            StructureViewBuilder svb = LanguageStructureViewBuilder.INSTANCE.forLanguage(f.getLanguage()) != null
                    ? LanguageStructureViewBuilder.INSTANCE.forLanguage(f.getLanguage()).getStructureViewBuilder(f)
                    : StructureViewBuilder.PROVIDER.getStructureViewBuilder(
                            f.getFileType(), f.getVirtualFile(), fixture.getProject());
            assertInstanceOf(svb, TreeBasedStructureViewBuilder.class);
            var model = ((TreeBasedStructureViewBuilder) svb).createStructureViewModel(fixture.getEditor());
            try {
                assertTrue("expected outline items for " + c.name, model.getRoot().getChildren().length > 0);
            } finally {
                model.dispose();
            }

            // Folding
            if (c.expectFold) {
                var folds = awaitRetryCancel(() -> LSPFileSupport.getSupport(f).getFoldingRangeSupport()
                        .getFoldingRanges(new FoldingRangeRequestParams(new TextDocumentIdentifier(uri))));
                assertFalse("expected folding ranges for " + c.name, folds.isEmpty());
            }

            // Inlay hints
            if (c.expectInlay) {
                var inlays = awaitRetryCancel(() -> ls.getServer().getTextDocumentService()
                        .inlayHint(new InlayHintParams(
                                new TextDocumentIdentifier(uri), new Range(new Position(0, 0), new Position(20, 0)))));
                assertFalse("expected inlay hints for " + c.name, inlays.isEmpty());
            }

            // Code lenses
            if (c.expectLens) {
                var lenses = awaitRetryCancel(() -> LSPFileSupport.getSupport(f).getCodeLensSupport()
                        .getCodeLenses(new CodeLensParams(new TextDocumentIdentifier(uri))))
                        .getCodeLensData();
                assertFalse("expected code lenses for " + c.name, lenses.isEmpty());
            }

            // Diagnostics in editor via doHighlighting()
            PsiFile bf = fixture.addFileToProject("bad_" + c.name, c.badContent);
            openAndConnect(bf);
            assertTrue("expected LSP diagnostic for " + c.name, waitUntil(() -> {
                var doc = ls.getServerWrapper().getOpenedDocuments().stream()
                        .filter(d -> d.getFile().equals(bf.getVirtualFile()))
                        .findFirst()
                        .orElse(null);
                return doc != null && !doc.getDiagnostics().isEmpty();
            }, 10_000));
            boolean hasDiag = waitUntil(
                    () -> highlight().stream().anyMatch(h -> h.getDescription() != null), 10_000);
            assertTrue("expected editor diagnostic for " + c.name, hasDiag);

            // Formatting
            if (c.unfmtContent != null) {
                PsiFile ff = fixture.addFileToProject("fmt_" + c.name, c.unfmtContent);
                openAndConnect(ff);
                String before = ff.getText();
                WriteCommandAction.runWriteCommandAction(fixture.getProject(), (Runnable) () ->
                        CodeStyleManager.getInstance(fixture.getProject()).reformat(ff));
                PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
                assertFalse("expected reformat to change " + c.name, before.equals(ff.getText()));
            }

            // Completion
            if (c.compContent != null) {
                PsiFile cf = fixture.addFileToProject("comp_" + c.name, c.compContent);
                fixture.configureFromExistingVirtualFile(cf.getVirtualFile());
                openAndConnect(cf);
                LookupElement[] items = fixture.completeBasic();
                if (items != null) {
                    assertTrue(
                            "expected ex:Thing1 completion in " + c.name,
                            Arrays.stream(items).anyMatch(e -> e.getLookupString().contains("Thing1")));
                } else {
                    assertTrue("expected Thing1 auto-completed in " + c.name, cf.getText().contains("Thing1"));
                }
            }
        }
    }

    /**
     * Reference code lenses resolve to {@code turtle.showReferences}: clicking a
     * 1-reference lens jumps to the reference in another file, and clicking 0-
     * and 2-reference lenses invokes {@code ShowReferencesAction} cleanly.
     */
    public void testReferenceCodeLensClickWorksEndToEnd() {
        PsiFile defs = fixture.addFileToProject("lens_defs.ttl",
                "@prefix ex: <http://example.org/> .\n"
                        + "ex:OneRef a ex:Class .\n"
                        + "ex:TwoRefs a ex:Class .\n"
                        + "ex:ZeroRefs a ex:Class .\n");
        PsiFile refs = fixture.addFileToProject("lens_refs.ttl",
                "@prefix ex: <http://example.org/> .\n"
                        + "ex:u1 ex:p ex:OneRef .\n"
                        + "ex:u2 ex:p ex:TwoRefs .\n"
                        + "ex:u3 ex:p ex:TwoRefs .\n");
        LanguageServerItem ls = openAndConnect(refs);
        openAndConnect(defs);

        var lensSupport = LSPFileSupport.getSupport(defs).getCodeLensSupport();
        List<CodeLensData> lenses = awaitRetryCancel(() -> lensSupport.getCodeLenses(new CodeLensParams(
                new TextDocumentIdentifier(ls.getClientFeatures().toString(defs.getVirtualFile())))))
                .getCodeLensData();
        assertEquals(3, lenses.size());

        LSPCodeLensProvider provider = new LSPCodeLensProvider();
        var ctx = new LSPCodeLensFeature.LSPCodeLensContext(defs, ls);

        boolean clickedOne = false;
        boolean clickedTwo = false;
        boolean clickedZero = false;
        for (CodeLensData data : lenses) {
            CodeLens resolved = await(ls.getServer().getTextDocumentService().resolveCodeLens(data.getCodeLens()));
            assertNotNull(resolved.getCommand());
            assertEquals("turtle.showReferences", resolved.getCommand().getCommand());
            var entry = ls.getClientFeatures().getCodeLensFeature().createCodeVisionEntry(resolved, provider.getId(), ctx);
            assertInstanceOf(entry, ClickableTextCodeVisionEntry.class);
            ClickableTextCodeVisionEntry clickable = (ClickableTextCodeVisionEntry) entry;

            String title = resolved.getCommand().getTitle();
            if ("1 reference".equals(title)) {
                fixture.openFileInEditor(defs.getVirtualFile());
                clickable.getOnClick().invoke(null, fixture.getEditor());
                assertTrue("1-reference lens should open lens_refs.ttl", waitUntil(() -> {
                    var ed = FileEditorManager.getInstance(fixture.getProject()).getSelectedTextEditor();
                    return ed != null && ed.getVirtualFile() != null
                            && "lens_refs.ttl".equals(ed.getVirtualFile().getName());
                }, 5000));
                var ed = FileEditorManager.getInstance(fixture.getProject()).getSelectedTextEditor();
                assertNotNull(ed);
                assertEquals(1, ed.getCaretModel().getLogicalPosition().line);
                clickedOne = true;
            } else if ("2 references".equals(title)) {
                fixture.openFileInEditor(defs.getVirtualFile());
                MouseEvent click = new MouseEvent(
                        fixture.getEditor().getContentComponent(),
                        MouseEvent.MOUSE_CLICKED, System.currentTimeMillis(), 0, 10, 10, 1, false);
                clickable.getOnClick().invoke(click, fixture.getEditor());
                PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
                clickedTwo = true;
            } else if ("0 references".equals(title)) {
                fixture.openFileInEditor(defs.getVirtualFile());
                clickable.getOnClick().invoke(null, fixture.getEditor());
                PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
                clickedZero = true;
            }
        }
        assertTrue(clickedOne && clickedTwo && clickedZero);
    }

    /** References and rename work across Turtle, OFN, OWL/XML, RDF/XML and SPARQL. */
    public void testCrossFileReferencesAndRename() {
        PsiFile defs = fixture.addFileToProject("rn_defs.ttl",
                "@prefix ex: <http://example.org/> .\n@prefix owl: <http://www.w3.org/2002/07/owl#> .\nex:OldClass a owl:Class .\n");
        PsiFile ttlUse = fixture.addFileToProject("rn_use.ttl",
                "@prefix ex: <http://example.org/> .\nex:i1 a ex:OldClass .\n");
        PsiFile ofnUse = fixture.addFileToProject("rn_use.ofn",
                "Prefix(ex:=<http://example.org/>)\nOntology(<http://example.org/o>\n  ClassAssertion(ex:OldClass ex:i2)\n)\n");
        PsiFile rqUse = fixture.addFileToProject("rn_use.rq",
                "PREFIX ex: <http://example.org/>\nSELECT ?s WHERE { ?s a ex:OldClass }\n");
        PsiFile owxUse = fixture.addFileToProject("rn_use.owx",
                "<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\">\n  <Prefix name=\"ex\" IRI=\"http://example.org/\"/>\n  <ClassAssertion>\n    <Class abbreviatedIRI=\"ex:OldClass\"/>\n    <NamedIndividual abbreviatedIRI=\"ex:i3\"/>\n  </ClassAssertion>\n</Ontology>\n");
        PsiFile rdfUse = fixture.addFileToProject("rn_use.rdf",
                "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" xmlns:ex=\"http://example.org/\">\n  <ex:OldClass rdf:about=\"http://example.org/i4\"/>\n</rdf:RDF>\n");

        LanguageServerItem ls = openAndConnect(defs);
        openAndConnect(ttlUse);
        openAndConnect(ofnUse);
        openAndConnect(rqUse);
        openAndConnect(owxUse);
        openAndConnect(rdfUse);
        fixture.openFileInEditor(defs.getVirtualFile());

        String defsUri = ls.getClientFeatures().toString(defs.getVirtualFile());
        var refLocs = await(ls.getServer().getTextDocumentService().references(new ReferenceParams(
                new TextDocumentIdentifier(defsUri), new Position(2, 4), new ReferenceContext(true))));
        assertEquals(6, refLocs.size());

        int offset = defs.getText().indexOf("OldClass") + 2;
        fixture.getEditor().getCaretModel().moveToOffset(offset);
        DataContext dc = SimpleDataContext.builder()
                .add(CommonDataKeys.PROJECT, fixture.getProject())
                .add(CommonDataKeys.EDITOR, fixture.getEditor())
                .add(CommonDataKeys.PSI_FILE, defs)
                .build();
        assertTrue(new LSPRenameHandler().isAvailableOnDataContext(dc));

        WorkspaceEdit edit = await(ls.getServer().getTextDocumentService().rename(new RenameParams(
                new TextDocumentIdentifier(defsUri), new Position(2, 4), "NewClass")));
        WriteCommandAction.runWriteCommandAction(fixture.getProject(), (Runnable) () ->
                LSPIJUtils.applyWorkspaceEdit(edit));
        PsiDocumentManager.getInstance(fixture.getProject()).commitAllDocuments();
        PlatformTestUtil.dispatchAllEventsInIdeEventQueue();

        for (PsiFile f : List.of(defs, ttlUse, ofnUse, rqUse, owxUse, rdfUse)) {
            assertTrue("expected NewClass in " + f.getName(), f.getText().contains("NewClass"));
            assertFalse("expected OldClass gone in " + f.getName(), f.getText().contains("OldClass"));
        }
    }

    /** Undeclared-prefix quick fix is offered as an intention and edits the file. */
    public void testQuickFixAddsMissingPrefix() {
        PsiFile f = fixture.addFileToProject("qf_prefix.ttl", "rdf:type rdfs:label \"x\" .\n");
        LanguageServerItem ls = openAndConnect(f);
        assertTrue("expected undeclared-prefix diagnostic", waitUntil(() -> {
            var doc = ls.getServerWrapper().getOpenedDocuments().stream()
                    .filter(d -> d.getFile().equals(f.getVirtualFile()))
                    .findFirst()
                    .orElse(null);
            return doc != null
                    && doc.getDiagnostics().stream().anyMatch(d -> d.toString().contains("undeclared-prefix"));
        }, 10_000));
        fixture.getEditor().getCaretModel().moveToOffset(1);
        IntentionAction[] found = new IntentionAction[1];
        assertTrue("expected missing-prefix quick fix", waitUntil(() -> {
            found[0] = fixture.getAvailableIntentions().stream()
                    .filter(a -> a.getText().contains("Add @prefix rdf:"))
                    .findFirst()
                    .orElse(null);
            return found[0] != null;
        }, 10_000));
        fixture.launchAction(found[0]);
        PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
        assertTrue(f.getText().contains("@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> ."));
    }

    /** Fetch-import quick fix fetches from a local listener and clears unresolved-import. */
    public void testFetchImportQuickFixFetchesFromLocalListener() throws Exception {
        HttpServer http = HttpServer.create(new InetSocketAddress("127.0.0.1", 0), 0);
        int port = http.getAddress().getPort();
        String importIri = "http://127.0.0.1:" + port + "/remote.ttl";
        String body = "@prefix rem: <http://example.org/rem#> .\n"
                + "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n"
                + "rem:RemoteClass a owl:Class .\n";
        http.createContext("/remote.ttl", ex -> {
            byte[] bytes = body.getBytes(StandardCharsets.UTF_8);
            ex.getResponseHeaders().add("Content-Type", "text/turtle");
            ex.sendResponseHeaders(200, bytes.length);
            try (OutputStream os = ex.getResponseBody()) {
                os.write(bytes);
            }
        });
        http.start();
        try {
            PsiFile f = fixture.addFileToProject("fetch_imp.ttl",
                    "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n"
                            + "<http://example.org/ont> a owl:Ontology ;\n"
                            + "    owl:imports <" + importIri + "> .\n");
            LanguageServerItem ls = openAndConnect(f);
            assertTrue("expected unresolved-import diagnostic", waitUntil(() -> {
                var doc = ls.getServerWrapper().getOpenedDocuments().stream()
                        .filter(d -> d.getFile().equals(f.getVirtualFile()))
                        .findFirst()
                        .orElse(null);
                return doc != null
                        && doc.getDiagnostics().stream().anyMatch(d -> d.toString().contains("unresolved-import"));
            }, 10_000));
            fixture.getEditor().getCaretModel().moveToOffset(f.getText().indexOf(importIri) + 5);
            IntentionAction[] found = new IntentionAction[1];
            assertTrue("expected fetch-import quick fix", waitUntil(() -> {
                found[0] = fixture.getAvailableIntentions().stream()
                        .filter(a -> a.getText().toLowerCase().contains("fetch"))
                        .findFirst()
                        .orElse(null);
                return found[0] != null;
            }, 10_000));
            fixture.launchAction(found[0]);
            assertTrue("expected unresolved-import diagnostic to clear", waitUntil(() -> {
                var doc = ls.getServerWrapper().getOpenedDocuments().stream()
                        .filter(d -> d.getFile().equals(f.getVirtualFile()))
                        .findFirst()
                        .orElse(null);
                return doc != null
                        && doc.getDiagnostics().stream().noneMatch(d -> d.toString().contains("unresolved-import"));
            }, 10_000));
        } finally {
            http.stop(0);
        }
    }

    /** Clicking the Run query lens on a SPARQL file opens the Markdown results document. */
    /** Without the panel (no JCEF), the server writes the results as Markdown and opens them. */
    public void testRunQueryLensOpensMarkdownResults() throws Exception {
        var saved = QueryResults.views;
        QueryResults.views = null;
        try {
            runQueryLensOpensMarkdownResults();
        } finally {
            QueryResults.views = saved;
        }
    }

    private void runQueryLensOpensMarkdownResults() throws Exception {
        PsiFile data = fixture.addFileToProject("rq_data.ttl",
                "@prefix ex: <http://example.org/> .\nex:alice ex:name \"Alice\" .\n");
        PsiFile rq = fixture.addFileToProject("rq_query.rq",
                "PREFIX ex: <http://example.org/>\nSELECT ?s ?n WHERE { ?s ex:name ?n }\n");
        LanguageServerItem ls = openAndConnect(data);
        openAndConnect(rq);

        var lenses = awaitRetryCancel(() -> LSPFileSupport.getSupport(rq).getCodeLensSupport()
                .getCodeLenses(new CodeLensParams(
                        new TextDocumentIdentifier(ls.getClientFeatures().toString(rq.getVirtualFile())))))
                .getCodeLensData();
        CodeLens runLens = lenses.stream()
                .map(CodeLensData::getCodeLens)
                .filter(l -> l.getCommand() != null && "turtle.runQuery".equals(l.getCommand().getCommand()))
                .findFirst()
                .orElse(null);
        assertNotNull("expected Run query lens", runLens);

        LSPCommandContext ctx = new LSPCommandContext(
                runLens.getCommand(), rq, LSPCommandContext.ExecutedBy.CODE_LENS, fixture.getEditor(), ls);
        assertTrue(CommandExecutor.executeCommand(ctx).exists());

        assertTrue("expected Markdown query results file to open", waitUntil(() ->
                Arrays.stream(FileEditorManager.getInstance(fixture.getProject()).getOpenFiles())
                        .anyMatch(v -> v.getName().endsWith(".md")), 10_000));
        VirtualFile md = Arrays.stream(FileEditorManager.getInstance(fixture.getProject()).getOpenFiles())
                .filter(v -> v.getName().endsWith(".md"))
                .findFirst()
                .orElseThrow();
        String results = new String(md.contentsToByteArray(), StandardCharsets.UTF_8);
        assertTrue("expected ex:alice in results: " + results, results.contains("ex:alice"));
        assertTrue("expected Alice in results: " + results, results.contains("\"Alice\""));
    }

    /**
     * With the panel, the client declares turtle/queryResults: the Run query
     * lens shows the server's result object in the document's Query Results
     * tab (no Markdown file), and the page's Rerun and Copy work.
     */
    public void testRunQueryLensShowsTheResultsPanel() {
        var saved = QueryResults.views;
        List<RecordingView> made = new java.util.concurrent.CopyOnWriteArrayList<>();
        QueryResults.views = () -> {
            RecordingView v = new RecordingView();
            made.add(v);
            return v;
        };
        try {
            PsiFile data = fixture.addFileToProject("panel_data.ttl",
                    "@prefix ex: <http://example.org/> .\nex:alice ex:name \"Alice\" .\n");
            PsiFile rq = fixture.addFileToProject("panel_query.rq",
                    "PREFIX ex: <http://example.org/>\nSELECT ?s ?n WHERE { ?s ex:name ?n }\n");
            LanguageServerItem ls = openAndConnect(data);
            openAndConnect(rq);
            CodeLens runLens = awaitRetryCancel(() -> LSPFileSupport.getSupport(rq).getCodeLensSupport()
                            .getCodeLenses(new CodeLensParams(
                                    new TextDocumentIdentifier(ls.getClientFeatures().toString(rq.getVirtualFile())))))
                    .getCodeLensData().stream()
                    .map(CodeLensData::getCodeLens)
                    .filter(l -> l.getCommand() != null && "turtle.runQuery".equals(l.getCommand().getCommand()))
                    .findFirst()
                    .orElseThrow();
            var entry = ls.getClientFeatures().getCodeLensFeature().createCodeVisionEntry(
                    runLens, new LSPCodeLensProvider().getId(), new LSPCodeLensFeature.LSPCodeLensContext(rq, ls));
            assertInstanceOf(entry, ClickableTextCodeVisionEntry.class);
            fixture.openFileInEditor(rq.getVirtualFile());
            ((ClickableTextCodeVisionEntry) entry).getOnClick().invoke(null, fixture.getEditor());

            boolean shown = waitUntil(() -> made.size() == 1 && made.get(0).done().size() == 1, 15_000);
            assertTrue("expected a result in the panel; pages " + made.size()
                    + (made.isEmpty() ? "" : ", shown " + made.get(0).shown), shown);
            RecordingView view = made.get(0);
            assertEquals("running", view.shown.get(0).get("phase").getAsString());
            String result = view.done().get(0).toString();
            assertTrue(result, result.contains("\"kind\":\"select\""));
            assertTrue(result, result.contains("http://example.org/alice"));
            assertTrue(result, result.contains("Alice"));
            assertFalse("no Markdown results with the panel", Arrays.stream(
                    FileEditorManager.getInstance(fixture.getProject()).getOpenFiles())
                    .anyMatch(v -> v.getName().endsWith(".md")));
            var window = com.intellij.openapi.wm.ToolWindowManager.getInstance(fixture.getProject())
                    .getToolWindow(QueryResults.TOOL_WINDOW);
            assertNotNull(window);
            assertNotNull(window.getContentManager().findContent("panel_query.rq"));

            // The page's Rerun: the same tab, with the reasoning chosen.
            view.post("{\"type\":\"rerun\",\"reasoning\":\"off\"}");
            assertTrue("expected a second result", waitUntil(() -> view.done().size() == 2, 15_000));
            assertEquals(1, made.size());
            assertEquals("off", view.done().get(1).getAsJsonObject("result").get("reasoning").getAsString());

            // The page's Copy: its text goes to the clipboard.
            view.post("{\"type\":\"copy\",\"text\":\"?s\\t?n\\n\"}");
            PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
            assertEquals("?s\t?n\n", com.intellij.openapi.ide.CopyPasteManager.getInstance()
                    .getContents(java.awt.datatransfer.DataFlavor.stringFlavor));
        } finally {
            QueryResults.views = saved;
        }
    }

    /**
     * A Query Results run whose server lookup the test holds: the lookups,
     * the commands a fake server was sent, and the pages made.
     */
    private static final class HeldRun implements AutoCloseable {
        final Supplier<ResultsView> savedViews = QueryResults.views;
        final java.util.function.Function<com.intellij.openapi.project.Project,
                CompletableFuture<org.eclipse.lsp4j.services.LanguageServer>> savedServers = QueryResults.servers;
        final List<RecordingView> made = new java.util.concurrent.CopyOnWriteArrayList<>();
        final List<CompletableFuture<org.eclipse.lsp4j.services.LanguageServer>> lookups =
                new java.util.concurrent.CopyOnWriteArrayList<>();
        final List<CompletableFuture<Object>> sent = new java.util.concurrent.CopyOnWriteArrayList<>();
        final org.eclipse.lsp4j.services.LanguageServer server = fakeServer(sent);
        final com.intellij.openapi.project.Project project;
        final String uri;
        /** Pages that record only the phase they are shown. */
        boolean light;

        HeldRun(com.intellij.openapi.project.Project project, String name) {
            this.project = project;
            this.uri = "file:///turtle-lsp-test/" + name;
            QueryResults.views = () -> {
                RecordingView v = new RecordingView();
                v.light = light;
                made.add(v);
                return v;
            };
            QueryResults.servers = p -> {
                CompletableFuture<org.eclipse.lsp4j.services.LanguageServer> f = new CompletableFuture<>();
                lookups.add(f);
                return f;
            };
        }

        void run(String reasoning) {
            QueryResults.getInstance(project).run(uri, reasoning);
            PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
        }

        /** Every lookup not done finds the fake server. */
        void lookupDone() {
            for (var f : lookups) f.complete(server);
            PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
        }

        /** Every command not done is answered with a result named after it. */
        void answer() {
            for (int i = 0; i < sent.size(); i++) sent.get(i).complete(result("command-" + i));
            // An answer is read on a pooled thread, then shown on the EDT.
            for (int i = 0; i < 5; i++) {
                sleep(20);
                PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
            }
        }

        /** Closes the query's tab, as its close button does. */
        void closeTab() {
            var window = com.intellij.openapi.wm.ToolWindowManager.getInstance(project).getToolWindow(QueryResults.TOOL_WINDOW);
            var content = window == null ? null : window.getContentManager().findContent(uri.substring(uri.lastIndexOf('/') + 1));
            if (content != null) window.getContentManager().removeContent(content, true);
            PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
        }

        @Override
        public void close() {
            closeTab();
            QueryResults.views = savedViews;
            QueryResults.servers = savedServers;
        }

        /** A result object, as LSP4IJ hands it over (Gson's maps keep the server's order). */
        static java.util.Map<String, Object> result(String name) {
            var answer = new java.util.LinkedHashMap<String, Object>();
            answer.put("kind", "ask");
            answer.put("boolean", true);
            var result = new java.util.LinkedHashMap<String, Object>();
            result.put("name", name);
            result.put("answer", answer);
            return result;
        }
    }

    /** A language server that records each command it is sent and answers when the test says. */
    private static org.eclipse.lsp4j.services.LanguageServer fakeServer(List<CompletableFuture<Object>> sent) {
        var workspace = new org.eclipse.lsp4j.services.WorkspaceService() {
            @Override
            public CompletableFuture<Object> executeCommand(org.eclipse.lsp4j.ExecuteCommandParams params) {
                CompletableFuture<Object> f = new CompletableFuture<>();
                sent.add(f);
                return f;
            }

            @Override
            public void didChangeConfiguration(org.eclipse.lsp4j.DidChangeConfigurationParams params) {}

            @Override
            public void didChangeWatchedFiles(org.eclipse.lsp4j.DidChangeWatchedFilesParams params) {}
        };
        return new org.eclipse.lsp4j.services.LanguageServer() {
            @Override
            public CompletableFuture<org.eclipse.lsp4j.InitializeResult> initialize(org.eclipse.lsp4j.InitializeParams params) {
                return new CompletableFuture<>();
            }

            @Override
            public CompletableFuture<Object> shutdown() {
                return new CompletableFuture<>();
            }

            @Override
            public void exit() {}

            @Override
            public org.eclipse.lsp4j.services.TextDocumentService getTextDocumentService() {
                return null;
            }

            @Override
            public org.eclipse.lsp4j.services.WorkspaceService getWorkspaceService() {
                return workspace;
            }
        };
    }

    /** A tab closed while the server is looked up sends no command. */
    public void testAClosedResultsTabStartsNoQuery() {
        try (HeldRun held = new HeldRun(fixture.getProject(), "closed.rq")) {
            held.run(null);
            assertEquals(1, held.lookups.size());
            held.closeTab();
            held.lookupDone();
            assertEquals("commands sent for a closed tab", 0, held.sent.size());
        }
    }

    /** Two runs of one query whose first lookup ends last: one command, for the second run. */
    public void testAnOlderLookupDoesNotStartOverANewerRun() {
        try (HeldRun held = new HeldRun(fixture.getProject(), "older.rq")) {
            held.run(null);
            held.run("off");
            assertEquals(2, held.lookups.size());
            held.lookups.get(1).complete(held.server);
            PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
            held.lookups.get(0).complete(held.server);
            PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
            assertEquals("commands sent", 1, held.sent.size());
            held.answer();
            RecordingView view = held.made.get(0);
            assertEquals(1, view.done().size());
            // Shown, so it is the second run's: an older run's answer is not.
            assertEquals("{\"phase\":\"done\",\"result\":{\"name\":\"command-0\",\"answer\":{\"kind\":\"ask\",\"boolean\":true}}}",
                    view.done().get(0).toString());
            // A rerun shows the last result while it runs.
            held.run("complete");
            assertEquals("{\"phase\":\"running\",\"reasoning\":\"complete\",\"result\":{\"name\":\"command-0\",\"answer\":{\"kind\":\"ask\",\"boolean\":true}}}",
                    view.shown.get(view.shown.size() - 1).toString());
        }
    }

    /**
     * For the events lookup done, answer arrived, rerun and tab closed, in
     * every order: each command sent is shown in a live tab or cancelled, and
     * a closed tab's page is shown nothing more.
     */
    public void testEveryOrderOfLookupAnswerAndCloseLeavesNoOrphanRun() {
        List<List<Character>> orders = new java.util.ArrayList<>();
        permutations(new java.util.ArrayList<>(List.of('L', 'A', 'R', 'C')), 0, orders);
        assertEquals(24, orders.size());
        for (List<Character> order : orders) {
            try (HeldRun held = new HeldRun(fixture.getProject(), "order-" + order.stream()
                    .map(String::valueOf).reduce("", String::concat) + ".rq")) {
                held.run(null);
                for (char event : order) {
                    switch (event) {
                        case 'L' -> held.lookupDone();
                        case 'A' -> held.answer();
                        case 'R' -> held.run("off");
                        default -> held.closeTab();
                    }
                }
                // Then everything left settles.
                held.lookupDone();
                held.answer();
                for (int i = 0; i < held.sent.size(); i++) {
                    String name = "command-" + i;
                    boolean shown = held.made.stream().anyMatch(v -> !v.disposed && v.done().stream()
                            .anyMatch(d -> name.equals(d.getAsJsonObject("result").get("name").getAsString())));
                    assertTrue(order + ": " + name + " is neither shown in a live tab nor cancelled",
                            shown || held.sent.get(i).isCancelled());
                }
                for (RecordingView v : held.made) {
                    if (v.disposed) assertEquals(order + ": shown after close", v.shownAtDispose, v.shown.size());
                }
            }
        }
    }

    /** A select answer of {@code rows} rows, as LSP4IJ hands it over: Gson's maps, lists and doubles. */
    private static Object largeAnswer(int rows) {
        StringBuilder b = new StringBuilder("{\"name\":\"large.rq\",\"files\":1,\"elapsedMs\":5,\"answer\":{\"kind\":\"select\",")
                .append("\"head\":{\"vars\":[\"s\",\"n\"]},\"results\":{\"bindings\":[");
        for (int i = 0; i < rows; i++) {
            if (i > 0) b.append(',');
            b.append("{\"s\":{\"type\":\"uri\",\"value\":\"http://example.org/item").append(i)
                    .append("\"},\"n\":{\"type\":\"literal\",\"value\":\"Item ").append(i).append("\"}}");
        }
        return new com.google.gson.Gson().fromJson(b.append("]}}}").toString(), Object.class);
    }

    /**
     * The longest wait, in ms, of a no-op posted to the EDT every 10 ms from
     * another thread, while this thread (the EDT) dispatches events until
     * {@code done}.
     */
    private static long longestEdtWait(BooleanSupplier done) {
        var longest = new java.util.concurrent.atomic.AtomicLong();
        var stop = new java.util.concurrent.atomic.AtomicBoolean();
        Thread poster = new Thread(() -> {
            while (!stop.get()) {
                long posted = System.nanoTime();
                var ran = new java.util.concurrent.CountDownLatch(1);
                com.intellij.openapi.application.ApplicationManager.getApplication()
                        .invokeLater(ran::countDown, com.intellij.openapi.application.ModalityState.any());
                try {
                    while (!ran.await(50, java.util.concurrent.TimeUnit.MILLISECONDS)) {
                        if (stop.get()) return;
                    }
                } catch (InterruptedException e) {
                    return;
                }
                longest.accumulateAndGet((System.nanoTime() - posted) / 1_000_000, Math::max);
                sleep(10);
            }
        });
        poster.start();
        try {
            long end = System.nanoTime() + 30_000_000_000L;
            while (!done.getAsBoolean()) {
                assertTrue("not done in 30 s", System.nanoTime() < end);
                PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
                sleep(1);
            }
            // The poster's last no-op runs too.
            sleep(30);
            PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
        } finally {
            stop.set(true);
            try {
                poster.join(5000);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
        }
        return longest.get();
    }

    /** A result of 100,000 rows: the EDT never waits more than 100 ms while it is shown. */
    public void testALargeResultKeepsTheUiResponsive() {
        Object raw = largeAnswer(100_000);
        try (HeldRun held = new HeldRun(fixture.getProject(), "large.rq")) {
            held.light = true;
            held.run(null);
            held.lookupDone();
            assertEquals(1, held.sent.size());
            RecordingView view = held.made.get(0);
            CompletableFuture.runAsync(() -> held.sent.get(0).complete(raw));
            long worst = longestEdtWait(() -> view.phases.contains("done"));
            System.out.println("turtle-lsp test: longest EDT wait while a 100,000-row result is shown: " + worst + " ms");
            assertTrue("the EDT waited " + worst + " ms", worst <= 100);
        }
    }

    /** An export of a 100,000-row result is written whole, and the EDT never waits more than 100 ms meanwhile. */
    public void testAnExportOfALargeResultIsWrittenWhole() throws Exception {
        Object raw = largeAnswer(100_000);
        StringBuilder csv = new StringBuilder("s,n\r\n");
        for (int i = 0; i < 100_000; i++) csv.append("http://example.org/item").append(i).append(",Item ").append(i).append("\r\n");
        String text = csv.toString();
        Path out = Files.createTempDirectory("turtle-lsp-export").resolve("large.csv");
        var saved = QueryResults.saver;
        QueryResults.saver = (project, dir, name, format) -> new com.intellij.openapi.vfs.VirtualFileWrapper(out.toFile());
        try (HeldRun held = new HeldRun(fixture.getProject(), "export.rq")) {
            held.light = true;
            held.run(null);
            held.lookupDone();
            CompletableFuture.runAsync(() -> held.sent.get(0).complete(raw));
            RecordingView view = held.made.get(0);
            assertTrue(waitUntil(() -> view.phases.contains("done"), 30_000));
            com.google.gson.JsonObject export = new com.google.gson.JsonObject();
            export.addProperty("type", "export");
            export.addProperty("format", "csv");
            export.addProperty("text", text);
            view.post(export.toString());
            int bytes = text.getBytes(StandardCharsets.UTF_8).length;
            long worst = longestEdtWait(() -> Files.isRegularFile(out) && out.toFile().length() == bytes);
            System.out.println("turtle-lsp test: longest EDT wait while a 100,000-row result is exported: " + worst + " ms");
            assertEquals(text, Files.readString(out, StandardCharsets.UTF_8));
            assertTrue("the EDT waited " + worst + " ms", worst <= 100);
        } finally {
            QueryResults.saver = saved;
            Files.deleteIfExists(out);
            Files.deleteIfExists(out.getParent());
        }
    }

    private static void permutations(List<Character> items, int k, List<List<Character>> out) {
        if (k == items.size()) {
            out.add(List.copyOf(items));
            return;
        }
        for (int i = k; i < items.size(); i++) {
            java.util.Collections.swap(items, k, i);
            permutations(items, k + 1, out);
            java.util.Collections.swap(items, k, i);
        }
    }

    /** A Query Results page that records what it is shown and posts what a test gives it. */
    private static final class RecordingView implements ResultsView {
        final List<com.google.gson.JsonObject> shown = new java.util.concurrent.CopyOnWriteArrayList<>();
        private java.util.function.Consumer<com.google.gson.JsonObject> handler = m -> {};

        List<com.google.gson.JsonObject> done() {
            return shown.stream().filter(v -> "done".equals(v.get("phase").getAsString())).toList();
        }

        void post(String message) {
            handler.accept(com.google.gson.JsonParser.parseString(message).getAsJsonObject());
        }

        @Override
        public @org.jetbrains.annotations.NotNull javax.swing.JComponent component() {
            return new javax.swing.JPanel();
        }

        /** The phase of each view shown. */
        final List<String> phases = new java.util.concurrent.CopyOnWriteArrayList<>();
        /** Records only the phases, and the length of the script JcefResultsView makes of the view. */
        boolean light;
        volatile long length;

        @Override
        public void show(@org.jetbrains.annotations.NotNull String view) {
            var phase = java.util.regex.Pattern.compile("^\\{\"phase\":\"(\\w+)\"").matcher(view);
            assertTrue(view.length() > 200 ? view.substring(0, 200) : view, phase.find());
            phases.add(phase.group(1));
            if (light) length = ("window.__turtleShow && window.__turtleShow(" + view + ")").length();
            else shown.add(com.google.gson.JsonParser.parseString(view).getAsJsonObject());
        }

        @Override
        public void onMessage(@org.jetbrains.annotations.NotNull java.util.function.Consumer<com.google.gson.JsonObject> h) {
            handler = h;
        }

        /** Closed, and how many views it had been shown then. */
        volatile boolean disposed;
        volatile int shownAtDispose;

        @Override
        public void dispose() {
            shownAtDispose = shown.size();
            disposed = true;
        }
    }

    /** Project settings in {@code turtle-lsp.json} load at startup and reload on change. */
    public void testTurtleLspJsonSettingsLoadAndReload() {
        VirtualFile tempRoot = LocalFileSystem.getInstance().refreshAndFindFileByPath(fixture.getTempDirPath());
        assertNotNull(tempRoot);
        PsiTestUtil.addModule(fixture.getProject(), ModuleType.EMPTY, "test", tempRoot);

        PsiFile settingsPsi = fixture.addFileToProject("turtle-lsp.json",
                "{\n"
                        + "  \"prefixes\": { \"myproj\": \"http://example.org/myproj#\" },\n"
                        + "  \"inlayHints\": { \"labels\": \"all\" },\n"
                        + "  \"lint\": { \"ignore\": [\"unused-prefix\"] }\n"
                        + "}\n");
        PsiFile f = fixture.addFileToProject("proj.ttl",
                "@prefix unused: <http://example.org/unused#> .\n"
                        + "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n"
                        + "myproj:Cat rdfs:label \"Cat\" .\n"
                        + "myproj:tom a myproj:Cat .\n");
        LanguageServerItem ls = openAndConnect(f);

        assertTrue("expected turtle-lsp.json to suppress unused-prefix and supply myproj:", waitUntil(() -> {
            var doc = ls.getServerWrapper().getOpenedDocuments().stream()
                    .filter(d -> d.getFile().equals(f.getVirtualFile()))
                    .findFirst()
                    .orElse(null);
            return doc != null && doc.getDiagnostics().isEmpty();
        }, 5000));

        var inlays = awaitRetryCancel(() -> ls.getServer().getTextDocumentService()
                .inlayHint(new InlayHintParams(
                        new TextDocumentIdentifier(ls.getClientFeatures().toString(f.getVirtualFile())),
                        new Range(new Position(0, 0), new Position(10, 0)))));
        assertTrue(
                "expected label inlay hints from inlayHints.labels=all",
                inlays.stream().anyMatch(i -> "Cat".equals(i.getLabel().getLeft())));

        // Updating turtle-lsp.json reloads settings via didChangeWatchedFiles.
        WriteCommandAction.runWriteCommandAction(fixture.getProject(), (Runnable) () -> {
            try {
                settingsPsi.getVirtualFile().setBinaryContent(("{\n"
                        + "  \"prefixes\": { \"myproj\": \"http://example.org/myproj#\" },\n"
                        + "  \"inlayHints\": { \"labels\": \"off\" }\n"
                        + "}\n").getBytes(StandardCharsets.UTF_8));
            } catch (Exception e) {
                throw new RuntimeException(e);
            }
        });
        assertTrue("expected unused-prefix after removing lint.ignore", waitUntil(() -> {
            var doc = ls.getServerWrapper().getOpenedDocuments().stream()
                    .filter(d -> d.getFile().equals(f.getVirtualFile()))
                    .findFirst()
                    .orElse(null);
            return doc != null
                    && doc.getDiagnostics().stream().anyMatch(d -> d.toString().contains("unused-prefix"));
        }, 5000));
    }

    /**
     * {@code fixture.doHighlighting()}, again when LSP4IJ restarted the daemon
     * during it. LSP4IJ refreshes its inlay hints when the server's answers
     * arrive, and that refresh restarts the daemon; when the restart lands
     * while the test highlights, the platform throws "changes are not allowed
     * during highlighting". The restart is LSP4IJ's, not this plugin's. Any
     * other error, or the same one 20 times in a row, still fails the test.
     */
    private List<HighlightInfo> highlight() {
        for (int tries = 1; ; tries++) {
            try {
                return fixture.doHighlighting();
            } catch (AssertionError e) {
                if (tries >= 20 || !restartedDuringHighlighting(e)) throw e;
                PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
            }
        }
    }

    private static boolean restartedDuringHighlighting(Throwable e) {
        for (Throwable t = e; t != null; t = t.getCause()) {
            String m = t.getMessage();
            if (m != null && m.contains("changes are not allowed during highlighting")) return true;
        }
        return false;
    }
}
