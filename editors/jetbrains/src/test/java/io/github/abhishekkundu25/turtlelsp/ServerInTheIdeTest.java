package io.github.abhishekkundu25.turtlelsp;

import com.intellij.codeInsight.daemon.impl.HighlightInfo;
import com.intellij.openapi.actionSystem.ActionManager;
import com.intellij.openapi.command.WriteCommandAction;
import com.intellij.openapi.editor.colors.CodeInsightColors;
import com.intellij.openapi.editor.highlighter.HighlighterIterator;
import com.intellij.openapi.editor.markup.TextAttributes;
import com.intellij.psi.PsiFile;
import com.intellij.testFramework.PlatformTestUtil;
import com.intellij.testFramework.UsefulTestCase;
import com.intellij.testFramework.fixtures.CodeInsightTestFixture;
import com.intellij.testFramework.fixtures.IdeaProjectTestFixture;
import com.intellij.testFramework.fixtures.IdeaTestFixtureFactory;
import com.intellij.testFramework.fixtures.TestFixtureBuilder;
import com.intellij.testFramework.fixtures.impl.TempDirTestFixtureImpl;
import com.redhat.devtools.lsp4ij.LanguageServerItem;
import com.redhat.devtools.lsp4ij.LanguageServerWrapper;
import com.redhat.devtools.lsp4ij.LanguageServiceAccessor;
import com.redhat.devtools.lsp4ij.commands.editor.ShowReferencesAction;
import java.awt.Color;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Collection;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.CompletableFuture;
import java.util.function.Predicate;
import java.util.function.Supplier;
import org.eclipse.lsp4j.Diagnostic;
import org.eclipse.lsp4j.DiagnosticSeverity;
import org.jetbrains.plugins.textmate.TextMateFileType;
import org.jetbrains.plugins.textmate.TextMateService;
import org.jetbrains.plugins.textmate.api.TextMateBundleProvider;

/**
 * The plugin in the IDE platform, with LSP4IJ and the server this repository
 * builds. The files are on disk; opening one starts turtle-lsp through the
 * plugin's factory and sends it the document, and the test reads the
 * diagnostics LSP4IJ receives for it.
 */
public class ServerInTheIdeTest extends UsefulTestCase {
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

    /** Waits for `future` on the EDT without blocking it, at most 60 s. */
    private static <T> T await(CompletableFuture<T> future) {
        long end = System.nanoTime() + 60_000_000_000L;
        while (!future.isDone()) {
            assertTrue("no answer in 60 s", System.nanoTime() < end);
            PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
            sleep(50);
        }
        return future.join();
    }

    private static void sleep(long ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException e) {
            throw new RuntimeException(e);
        }
    }

    /** The language servers LSP4IJ gives the opened file. */
    private List<LanguageServerItem> servers(PsiFile file) {
        fixture.openFileInEditor(file.getVirtualFile());
        return await(LanguageServiceAccessor.getInstance(fixture.getProject())
                .getLanguageServers(file, f -> true, f -> true));
    }

    /**
     * The diagnostics LSP4IJ holds for the open `file`, the ones the editor
     * shows, once they match (60 s). LSP4IJ pulls them after each change.
     */
    private List<Diagnostic> diagnosticsUntil(PsiFile file, Predicate<List<Diagnostic>> wanted) {
        List<LanguageServerItem> items = servers(file);
        assertEquals(1, items.size());
        return diagnosticsUntil(file, () -> List.of(items.get(0).getServerWrapper()), wanted);
    }

    /** As above, from whichever of the `wrappers` has the file open. */
    private static List<Diagnostic> diagnosticsUntil(
            PsiFile file, Supplier<Collection<LanguageServerWrapper>> wrappers, Predicate<List<Diagnostic>> wanted) {
        var vfile = file.getVirtualFile();
        long end = System.nanoTime() + 60_000_000_000L;
        List<Diagnostic> last = List.of();
        while (System.nanoTime() < end) {
            var doc = wrappers.get().stream()
                    .flatMap(w -> w.getOpenedDocuments().stream())
                    .filter(d -> d.getFile().equals(vfile)).findFirst().orElse(null);
            if (doc != null) {
                last = List.copyOf(doc.getDiagnostics());
                if (wanted.test(last)) return last;
            }
            PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
            sleep(100);
        }
        fail("no matching diagnostics in 60 s; last: " + last);
        return last;
    }

    private static boolean hasError(List<Diagnostic> ds) {
        return ds.stream().anyMatch(d -> d.getSeverity() == DiagnosticSeverity.Error);
    }

    public void testTheBundleHasTheGrammars() {
        var bundles = new TurtleTextMateBundles().getBundles();
        assertEquals(1, bundles.size());
        var reader = TextMateService.getInstance().readBundle(bundles.get(0).getPath());
        assertNotNull("the bundle does not read", reader);
        List<String> matchers = kotlin.sequences.SequencesKt.toList(reader.readGrammars()).stream()
                .flatMap(g -> g.getFileNameMatchers().stream())
                .map(Object::toString)
                .sorted()
                .toList();
        assertEquals(List.of("Extension(extension=nq)", "Extension(extension=nt)", "Extension(extension=ofn)",
                "Extension(extension=owx)", "Extension(extension=rq)", "Extension(extension=ru)",
                "Extension(extension=sparql)", "Extension(extension=trig)", "Extension(extension=ttl)",
                "Extension(extension=turtle)"), matchers);
    }

    /** The Query Results page is the VS Code extension's view and styles, built into the plugin. */
    public void testTheQueryResultsPageHasTheVsCodeView() {
        String page = JcefResultsView.page("", "", true);
        assertTrue(page.contains("export function parseAnswer"));
        assertTrue(page.contains("export function tsvOf"));
        assertTrue(page.contains(".summary"));
        // The host half before the view, in one module, so the view's functions are in scope.
        assertTrue(page.indexOf("window.__turtleShow") < page.indexOf("export function parseAnswer"));
        assertEquals(1, page.split("<script type=\"module\">", -1).length - 1);
        // The view is inlined as it is, not bundled: an import would not load.
        assertFalse(java.util.regex.Pattern.compile("(?m)^import\\b").matcher(page).find());
    }

    /**
     * The TextMate bundle must be registered under IntelliJ's real extension
     * point ({@code com.intellij.textmate.bundleProvider}) and actually colour
     * tokens in the editor — especially {@code .ofn}, which has no LSP semantic
     * tokens, and {@code .ru}, which otherwise falls back to Ruby.
     */
    public void testTextMateBundleHighlightsOfnAndOtherLanguages() {
        assertTrue(
                "TurtleTextMateBundles must be registered on com.intellij.textmate.bundleProvider",
                TextMateBundleProvider.Companion.getEP_NAME().getExtensionList().stream()
                        .anyMatch(TurtleTextMateBundles.class::isInstance));

        String ofn = "Prefix(ex:=<http://example.org/>)\n"
                + "# Individual: <http://example.org/x>\n"
                + "Ontology(<http://example.org/o>\n"
                + "  AnnotationAssertion(ex:label ex:x \"hello\"@en)\n"
                + "  ClassAssertion(ex:C ex:x)\n"
                + "  DisjointClasses(ex:C ex:D)\n"
                + "  AnnotationAssertion(<http://www.w3.org/ns/shacl#maxCount> _:genid1 1)\n"
                + ")\n";
        PsiFile ofnFile = fixture.addFileToProject("sample.ofn", ofn);
        assertEquals(TextMateFileType.INSTANCE, ofnFile.getFileType());
        var ofnDesc = TextMateService.getInstance().getLanguageDescriptorByFileName("sample.ofn");
        assertNotNull("no TextMate descriptor for .ofn", ofnDesc);
        assertEquals("source.ofn", ofnDesc.getScopeName());

        fixture.openFileInEditor(ofnFile.getVirtualFile());
        Set<Color> ofnColors = new HashSet<>();
        boolean coloredKeyword = false;
        boolean coloredComment = false;
        boolean coloredString = false;
        boolean coloredNumber = false;
        HighlighterIterator it = fixture.getEditor().getHighlighter().createIterator(0);
        while (!it.atEnd()) {
            TextAttributes attrs = it.getTextAttributes();
            String token = ofn.substring(it.getStart(), it.getEnd());
            Color fg = attrs == null ? null : attrs.getForegroundColor();
            if (fg != null) ofnColors.add(fg);
            if ("AnnotationAssertion".equals(token) && fg != null) coloredKeyword = true;
            if (token.startsWith("# Individual") && fg != null) coloredComment = true;
            if (token.contains("hello") && fg != null) coloredString = true;
            if ("1".equals(token) && fg != null) coloredNumber = true;
            it.advance();
        }
        assertTrue("OFN keywords should be coloured", coloredKeyword);
        assertTrue("OFN comments should be coloured", coloredComment);
        assertTrue("OFN strings should be coloured", coloredString);
        assertTrue("OFN numbers should be coloured", coloredNumber);
        assertTrue("OFN editor should have multiple token colours, got " + ofnColors.size(), ofnColors.size() >= 4);

        Map<String, String> expectedScopes = Map.of(
                "a.ttl", "source.turtle",
                "a.TTL", "source.turtle",
                "a.turtle", "source.turtle",
                "a.trig", "source.trig",
                "a.nt", "source.ntriples",
                "a.nq", "source.nquads",
                "a.rq", "source.sparql",
                "a.sparql", "source.sparql",
                "a.ru", "source.sparql",
                "a.OFN", "source.ofn");
        for (var entry : expectedScopes.entrySet()) {
            var desc = TextMateService.getInstance().getLanguageDescriptorByFileName(entry.getKey());
            assertNotNull("no TextMate descriptor for " + entry.getKey(), desc);
            assertEquals(entry.getKey(), entry.getValue(), desc.getScopeName());
        }
    }

    /**
     * OWL/XML ({@code .owx}) has no LSP semantic tokens and is not in IntelliJ's
     * bundled XML TextMate grammar (unlike {@code .rdf} and {@code .owl}), so
     * the plugin's TextMate bundle must give it XML highlighting.
     */
    public void testOwlXmlIsHighlightedAsXml() {
        String owx = "<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\">\n"
                + "  <!-- note -->\n"
                + "  <ClassAssertion>\n"
                + "    <Class abbreviatedIRI=\"ex:C\"/>\n"
                + "  </ClassAssertion>\n"
                + "</Ontology>\n";
        PsiFile file = fixture.addFileToProject("sample.owx", owx);
        assertEquals(TextMateFileType.INSTANCE, file.getFileType());
        assertNotNull(TextMateService.getInstance().getLanguageDescriptorByFileName("sample.owx"));
        assertNotNull(TextMateService.getInstance().getLanguageDescriptorByFileName("sample.OWX"));
        fixture.openFileInEditor(file.getVirtualFile());
        Set<Color> colors = new HashSet<>();
        HighlighterIterator it = fixture.getEditor().getHighlighter().createIterator(0);
        while (!it.atEnd()) {
            TextAttributes attrs = it.getTextAttributes();
            if (attrs != null && attrs.getForegroundColor() != null) {
                colors.add(attrs.getForegroundColor());
            }
            it.advance();
        }
        assertTrue("OWX editor should have multiple XML token colours, got " + colors.size(), colors.size() >= 3);
    }

    public void testTurtleLspServesTheFileTypesAndNoOther() {
        for (String name : List.of("a.ttl", "a.trig", "a.nt", "a.nq", "a.jsonld", "a.ofn", "a.rdf", "a.owx", "a.rq")) {
            PsiFile file = fixture.addFileToProject(name, "");
            List<LanguageServerItem> items = servers(file);
            assertEquals(name, List.of(TurtleLanguageServerFactory.SERVER_ID),
                    items.stream().map(i -> i.getServerDefinition().getId()).toList());
        }
        PsiFile text = fixture.addFileToProject("a.txt", "ex:a ex:b ex:c .\n");
        fixture.openFileInEditor(text.getVirtualFile());
        assertEmpty(await(LanguageServiceAccessor.getInstance(fixture.getProject())
                .getLanguageServers(text, f -> true, f -> true)));
    }

    /**
     * As in the IDE: no configured path, and nothing asks LSP4IJ for the
     * server; opening the file starts the binary the plugin bundles.
     */
    public void testOpeningAFileStartsTheBundledServer() {
        TurtleLspSettings.getInstance().getState().serverPath = "";
        Path bundled = TurtleLanguageServerFactory.bundled();
        assertNotNull("no plugin folder", bundled);
        assertTrue("the test sandbox has no server at " + bundled, Files.isExecutable(bundled));
        PsiFile file = fixture.addFileToProject("open.ttl", "ex:a ex:b ex:c .\n");
        fixture.openFileInEditor(file.getVirtualFile());
        var accessor = LanguageServiceAccessor.getInstance(fixture.getProject());
        diagnosticsUntil(file, () -> accessor.getStartedServers().stream()
                .filter(w -> w.getServerDefinition().getId().equals(TurtleLanguageServerFactory.SERVER_ID))
                .toList(), ServerInTheIdeTest::hasError);
    }

    /** A reference lens runs `turtle.showReferences`, a client command: LSP4IJ looks it up as an action. */
    public void testTheReferenceLensCommandIsAnAction() {
        assertInstanceOf(ActionManager.getInstance().getAction("turtle.showReferences"), ShowReferencesAction.class);
    }

    public void testAnUndeclaredPrefixInTurtleIsAnError() {
        PsiFile file = fixture.addFileToProject("a.ttl", "ex:a ex:b ex:c .\n");
        diagnosticsUntil(file, ds -> ds.stream().anyMatch(d ->
                d.getSeverity() == DiagnosticSeverity.Error && d.toString().contains("undeclared-prefix")));
    }

    public void testASparqlSyntaxErrorIsAnError() {
        PsiFile file = fixture.addFileToProject("q.rq", "SELECT ?s WHERE { ?s ?p }\n");
        diagnosticsUntil(file, ServerInTheIdeTest::hasError);
    }

    public void testAnEditInTheIdeReachesTheServer() {
        PsiFile file = fixture.addFileToProject("fix.ttl", "ex:a ex:b ex:c .\n");
        diagnosticsUntil(file, ServerInTheIdeTest::hasError);
        WriteCommandAction.runWriteCommandAction(fixture.getProject(), () ->
                fixture.getEditor().getDocument().insertString(0, "@prefix ex: <http://example.org/> .\n"));
        diagnosticsUntil(file, ds -> !hasError(ds));
    }

    /**
     * Semantic tokens with the {@code deprecated} or {@code undescribed}
     * modifier must get {@link CodeInsightColors#DEPRECATED_ATTRIBUTES}, as
     * LSP4IJ's default colours provider ignores both modifiers.
     */
    public void testDeprecatedAndUndescribedSemanticTokensUseDeprecatedStyle() {
        StringBuilder defsText = new StringBuilder(
                "@prefix ex: <http://example.org/> .\n"
                        + "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n"
                        + "ex:RealClass a owl:Class .\n"
                        + "ex:OldClass a owl:Class ; owl:deprecated true .\n");
        // Enough described terms so ex: counts as an own namespace (80%).
        for (int i = 0; i < 8; i++) {
            defsText.append("ex:Term").append(i).append(" a owl:Class .\n");
        }
        PsiFile defs = fixture.addFileToProject("sem_defs.ttl", defsText.toString());
        PsiFile use = fixture.addFileToProject("sem_use.ttl",
                "@prefix ex: <http://example.org/> .\n"
                        + "ex:Term0 a ex:RealClass, ex:OldClass, ex:GhostClass .\n");
        servers(defs);
        servers(use);
        List<HighlightInfo> highlights = List.of();
        long start = System.nanoTime();
        long end = start + 15_000_000_000L;
        while (System.nanoTime() < end) {
            try {
                highlights = highlight();
            } catch (AssertionError e) {
                // An error the IDE logged while highlighting (the test framework
                // throws it here): say when, and what was highlighted before.
                throw new AssertionError("highlighting failed after " + (System.nanoTime() - start) / 1_000_000
                        + " ms; highlighted before: " + seen(highlights), e);
            }
            boolean hasReal = highlights.stream()
                    .anyMatch(h -> "RealClass".equals(h.getText())
                            && h.forcedTextAttributesKey != null
                            && !CodeInsightColors.DEPRECATED_ATTRIBUTES.equals(h.forcedTextAttributesKey));
            boolean hasDeprecated = highlights.stream()
                    .anyMatch(h -> "OldClass".equals(h.getText())
                            && CodeInsightColors.DEPRECATED_ATTRIBUTES.equals(h.forcedTextAttributesKey));
            boolean hasUndescribed = highlights.stream()
                    .anyMatch(h -> "GhostClass".equals(h.getText())
                            && CodeInsightColors.DEPRECATED_ATTRIBUTES.equals(h.forcedTextAttributesKey));
            if (hasReal && hasDeprecated && hasUndescribed) return;
            PlatformTestUtil.dispatchAllEventsInIdeEventQueue();
            sleep(150);
        }
        fail("expected OldClass and GhostClass to use DEPRECATED_ATTRIBUTES; got " + seen(highlights));
    }

    /** The highlights with forced attributes, as text->key. */
    private static List<String> seen(List<HighlightInfo> highlights) {
        return highlights.stream()
                .filter(h -> h.forcedTextAttributesKey != null)
                .map(h -> h.getText() + "->" + h.forcedTextAttributesKey.getExternalName())
                .toList();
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
