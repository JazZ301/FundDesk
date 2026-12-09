package app.funddesk.mobile

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.content.Intent
import android.widget.RemoteViews
import org.json.JSONObject
import java.io.File

class FundDeskWidgetProvider : AppWidgetProvider() {
    override fun onUpdate(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetIds: IntArray
    ) {
        appWidgetIds.forEach { widgetId ->
            appWidgetManager.updateAppWidget(widgetId, buildViews(context))
        }
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        if (intent.action == ACTION_REFRESH) {
            val manager = AppWidgetManager.getInstance(context)
            val ids = manager.getAppWidgetIds(
                android.content.ComponentName(context, FundDeskWidgetProvider::class.java)
            )
            ids.forEach { manager.updateAppWidget(it, buildViews(context)) }
        }
    }

    private fun buildViews(context: Context): RemoteViews {
        val views = RemoteViews(context.packageName, R.layout.funddesk_widget)
        val snapshot = readSnapshot(context)
        views.setTextViewText(R.id.widget_points, snapshot.optString("points", "—"))
        views.setTextViewText(R.id.widget_rate, snapshot.optString("rate", "—"))
        views.setTextViewText(R.id.widget_profit, snapshot.optString("dayProfit", "¥—"))
        views.setTextViewText(R.id.widget_updated, snapshot.optString("updatedAt", "打开 App 后更新"))
        views.setTextViewText(
            R.id.widget_value,
            snapshot.optString("holdingValue", "¥—")
        )
        views.setTextColor(
            R.id.widget_rate,
            when (snapshot.optInt("rateTone", 0)) {
                1 -> 0xFFFF8B84.toInt()
                -1 -> 0xFF62DDB0.toInt()
                else -> 0xFFD2DCEC.toInt()
            }
        )
        views.setTextColor(
            R.id.widget_profit,
            when (snapshot.optInt("profitTone", 0)) {
                1 -> 0xFFFF8B84.toInt()
                -1 -> 0xFF62DDB0.toInt()
                else -> 0xFFD2DCEC.toInt()
            }
        )
        val launch = Intent(context, MainActivity::class.java)
        val pending = PendingIntent.getActivity(
            context,
            0,
            launch,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        views.setOnClickPendingIntent(R.id.widget_root, pending)
        return views
    }

    private fun readSnapshot(context: Context): JSONObject {
        return try {
            val file = File(context.dataDir, "FundDeskMobile/widget.json")
            JSONObject(file.readText())
        } catch (_: Exception) {
            JSONObject()
        }
    }

    companion object {
        const val ACTION_REFRESH = "app.funddesk.mobile.WIDGET_REFRESH"
    }
}
