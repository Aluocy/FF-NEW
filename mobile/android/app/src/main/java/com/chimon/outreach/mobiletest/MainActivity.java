package com.chimon.outreach.mobiletest;

import android.app.Activity;
import android.net.Uri;
import android.os.Bundle;
import android.webkit.WebResourceRequest;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.TextView;

public class MainActivity extends Activity {
    private WebView view;
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        Uri start=Uri.parse(BuildConfig.CHIMON_URL);
        if (!"https".equals(start.getScheme()) || start.getHost()==null || !"/mobile".equals(start.getPath()) || start.getUserInfo()!=null) {
            TextView hint = new TextView(this);
            hint.setText("构建时请配置有效的 CHIMON 测试 HTTPS /mobile 地址。");
            setContentView(hint);
            return;
        }
        view=new WebView(this);
        view.setBackgroundColor(0xff151318);
        view.getSettings().setJavaScriptEnabled(true);
        view.getSettings().setAllowFileAccess(false);
        view.getSettings().setAllowContentAccess(false);
        view.setWebViewClient(new WebViewClient(){
            @Override public boolean shouldOverrideUrlLoading(WebView webView, WebResourceRequest req){
                Uri next=req.getUrl();
                return !"https".equals(next.getScheme()) || !start.getHost().equalsIgnoreCase(next.getHost()) || start.getPort()!=next.getPort() || !"/mobile".equals(next.getPath());
            }
        });
        setContentView(view);
        view.loadUrl(start.toString());
    }
    @Override public void onDestroy(){if(view!=null)view.destroy();super.onDestroy();}
}
