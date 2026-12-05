package io.github.abhishekkundu25.turtlelsp;

import com.intellij.openapi.editor.colors.CodeInsightColors;
import com.intellij.openapi.editor.colors.TextAttributesKey;
import com.intellij.psi.PsiFile;
import com.redhat.devtools.lsp4ij.features.semanticTokens.DefaultSemanticTokensColorsProvider;
import java.util.List;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

/**
 * Semantic token colours on top of LSP4IJ's defaults: deprecated and
 * undescribed terms get {@link CodeInsightColors#DEPRECATED_ATTRIBUTES}, as
 * the VS Code extension maps {@code *.undescribed} to {@code invalid.deprecated}.
 */
public final class TurtleSemanticTokensColorsProvider extends DefaultSemanticTokensColorsProvider {
    @Override
    public @Nullable TextAttributesKey getTextAttributesKey(
            @NotNull String tokenType, @NotNull List<String> tokenModifiers, @NotNull PsiFile file) {
        if (tokenModifiers.contains("deprecated") || tokenModifiers.contains("undescribed")) {
            return CodeInsightColors.DEPRECATED_ATTRIBUTES;
        }
        return super.getTextAttributesKey(tokenType, tokenModifiers, file);
    }
}
