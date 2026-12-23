package app.mohasib.community

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.print.PrintAttributes
import android.print.PrintManager
import android.util.Base64
import android.view.View
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.content.FileProvider
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // الواجهة في الجزء الظاهر من الشاشة فقط: لا تحت شريط الحالة ولا أزرار الهاتف ولا لوحة المفاتيح.
    // متصفح النظام (WebView) لا يخبر الصفحة بهذه الحواف قبل إصداره 139، وهواتف كثيرة عليها أقدم منه.
    @Suppress("DEPRECATION")
    window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
    ViewCompat.setOnApplyWindowInsetsListener(findViewById<View>(android.R.id.content)) { view, insets ->
      val types = WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
      val edges = insets.getInsets(types)
      view.setPadding(edges.left, edges.top, edges.right, edges.bottom)
      WindowInsetsCompat.Builder(insets).setInsets(types, Insets.NONE).build()
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    webView.addJavascriptInterface(Bridge(this, webView), "MohasibAndroid")
    // زر الرجوع تتولاه الواجهة (goBack في app.js). وإن لم يُفتح فيها شيء ينزل التطبيق إلى الخلفية كما هو، فلا تضيع السلة.
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        webView.evaluateJavascript("goBack()") { if (it != "true") moveTaskToBack(true) }
      }
    })
  }
}

/** ما لا يستطيعه متصفح النظام وحده: الطباعة والمشاركة وفتح واتساب. تستدعيه الواجهة باسم MohasibAndroid (app.js وprint.js). */
class Bridge(private val activity: MainActivity, private val webView: WebView) {
  private fun mils(mm: Double) = Math.round(mm * 1000 / 25.4).toInt()

  /** يطبع ما في #print. القياس بالمليمتر، والهامش نفسه الذي في @page */
  @JavascriptInterface
  fun print(title: String, width: Double, height: Double) = activity.runOnUiThread {
    val margin = mils(if (width >= 200) 10.0 else if (width >= 70) 3.0 else 1.0)
    // إيصال أقصر من عرضه يعدّه أندرويد ورقة عرضية، فقد يدور على الطابعة
    val tall = if (width in 70.0..200.0) maxOf(height, width + 1) else height
    val paper = if (width >= 200) PrintAttributes.MediaSize.ISO_A4 else PrintAttributes.MediaSize("mohasib", "${width.toInt()}×${tall.toInt()} mm", mils(width), mils(tall))
    val attributes = PrintAttributes.Builder().setMediaSize(paper).setMinMargins(PrintAttributes.Margins(margin, margin, margin, margin)).build()
    (activity.getSystemService(Context.PRINT_SERVICE) as PrintManager).print(title, webView.createPrintDocumentAdapter(title), attributes)
  }

  @JavascriptInterface
  fun shareFile(name: String, mime: String, data: String) {
    val dir = File(activity.cacheDir, "share").apply { deleteRecursively(); mkdirs() } // لا تتراكم الفواتير المشاركة
    val file = File(dir, File(name).name).apply { writeBytes(Base64.decode(data, Base64.DEFAULT)) }
    val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)
    share(Intent(Intent.ACTION_SEND).setType(mime).putExtra(Intent.EXTRA_STREAM, uri).apply {
      clipData = ClipData.newRawUri(name, uri)
      addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    })
  }

  @JavascriptInterface
  fun shareText(text: String) = share(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text))

  private fun share(intent: Intent) = activity.runOnUiThread { activity.startActivity(Intent.createChooser(intent, null)) }

  /** false: لا تطبيق يفتح الرابط */
  @JavascriptInterface
  fun openUrl(url: String): Boolean {
    if (!url.startsWith("https://")) return false
    return try {
      activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
      true
    } catch (_: ActivityNotFoundException) {
      false
    }
  }
}
