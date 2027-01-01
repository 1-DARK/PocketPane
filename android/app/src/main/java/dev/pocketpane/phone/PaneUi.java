package dev.pocketpane.phone;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.view.Gravity;
import android.view.View;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;

/** Shared appearance for pairing, saved Macs and settings. */
final class PaneUi {
    private final Context context;
    PaneUi(Context context) { this.context = context; }
    int dp(int value) { return Math.round(value * context.getResources().getDisplayMetrics().density); }
    LinearLayout.LayoutParams space(int margin) {
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-1, -2);
        params.topMargin = dp(margin);
        return params;
    }
    private GradientDrawable shape(int color, int radius) {
        GradientDrawable background = new GradientDrawable();
        background.setColor(color);
        background.setCornerRadius(dp(radius));
        return background;
    }
    LinearLayout card(LinearLayout parent, boolean blue) {
        LinearLayout box = new LinearLayout(context);
        box.setOrientation(LinearLayout.VERTICAL);
        GradientDrawable surface = shape(context.getColor(R.color.surface), 20);
        if (blue) {
            surface.setOrientation(GradientDrawable.Orientation.TL_BR);
            surface.setColors(new int[] {0xff172a77, 0xff2856df});
        } else surface.setStroke(dp(1), context.getColor(R.color.line));
        box.setBackground(surface);
        int inset = dp(blue ? 20 : 14);
        box.setPadding(inset, inset, inset, inset);
        parent.addView(box, space(blue ? 20 : 12));
        return box;
    }
    TextView text(LinearLayout parent, String value, int size, int color, int top, boolean bold) {
        TextView label = new TextView(context);
        label.setText(value);
        label.setTextColor(color);
        label.setTextSize(size);
        label.setLineSpacing(0, 1.1f);
        if (bold) label.setTypeface(Typeface.DEFAULT, Typeface.BOLD);
        parent.addView(label, space(top));
        return label;
    }
    Button button(LinearLayout parent, String text, View.OnClickListener action) {
        Button button = new Button(context);
        button.setText(text);
        button.setAllCaps(false);
        button.setTextSize(15);
        button.setLetterSpacing(0);
        button.setMinWidth(0);
        button.setMinimumWidth(0);
        button.setMinHeight(dp(48));
        button.setMinimumHeight(dp(48));
        button.setGravity(Gravity.CENTER);
        button.setStateListAnimator(null);
        button.setElevation(0);
        button.setBackgroundTintList(null);
        button.setOnClickListener(action);
        parent.addView(button, space(8));
        style(button, context.getColor(R.color.tint), context.getColor(R.color.accent));
        return button;
    }
    void style(Button button, int fill, int ink) {
        button.setBackground(new RippleDrawable(ColorStateList.valueOf(0x406999ee), shape(fill, 13), null));
        button.setPadding(dp(12), dp(11), dp(12), dp(11));
        button.setTextColor(new ColorStateList(new int[][] {{-android.R.attr.state_enabled}, {}},
            new int[] {Color.argb(170, Color.red(ink), Color.green(ink), Color.blue(ink)), ink}));
    }
}
