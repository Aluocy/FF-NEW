# 非洲客户表 · 待复核诊断

来源：2026-11-26 读取的本机任务 SQLite 快照。按公司去重，每家公司用 Excel 首次出现的行号标识。每家按首个匹配的主要原因只计一次；一条备注可能涉及多个站点或多次搜索。

快照中有 146 家待复核，另有 3 家未查到。最长连续待复核为 60 家（Excel 第 276–505 行之间）。该范围内还有重复邮箱行，因此不是连续 230 个公司。

| 类别 | 家数 | 建议 |
| --- | ---: | --- |
| WCA 搜索提交失败 | 124 | 优先用新版试跑，验证表单和公开结果页后备入口；连续同站异常时暂停。 |
| 结果列表不明确 | 13 | 先验证名录结果和空态；没有明确提示时不要判成未查到。 |
| 候选身份未确认 | 6 | 可先补官网域名、国家、城市、JC 会员号等身份线索。对表里以竖线分隔的别名，可进一步支持逐个搜索。 |
| JC 公司风险提示 | 3 | 由人工核对风险及商业判断；不要放宽这一类的规则。 |
| 未查到（单列） | 3 | 若有可靠资料，可打开该公司详情后单独补录。 |

主要证据是「无法提交公司名搜索」在 WCA 路径大量重复出现。当时没有保存网页快照或 HTTP 状态，不能据此确定是站点限制、登录会话变化、页面异常还是旧版识别不到表单。未查到的结果单独列出。

## 0.1.11：与手动搜索对照

在独立 Chrome 打开 WCA 公开名录，手动选择 Company Name、输入公司名并点击搜索，没有操作联盟控件。网页自行提交默认选项。新版扩展点击后的请求地址、以及从表单提取的备用地址，均与手动提交的地址完全一致。扩展不再设置联盟选项，也不维护固定编号。

将同一份手动表单参数用于下列五家历史样本时，五家均返回了对应候选；对照请求只移除网页默认的网络字段时，五家均没有返回对应候选。以上为公开名录验证，未使用用户登录会话或调用模型。

## 0.1.10 抽样复测

使用以下五家的公司名称，通过新版备用链接查询 WCA 公开名录，并用扩展的页面解析函数读取结果及详情。新版按网页当时提供的 17 个网络选项组织查询，将 Members not found 识别为明确空结果，并适配从 WCA 指向 ELITE 的详情。

| Excel 首行 | 公司 | 备用查询结果 |
| ---: | --- | --- |
| 281 | Egyptian Global Logistics (EGL) | 找到两处分公司并读到简介；原表会员号对应 Alexandria。 |
| 292 | First Global Logistics | 找到 Alexandria 并读到简介。另一次网络复测遇到超时。 |
| 342 | Al Badr Group | 找到 Cairo 并读到简介。 |
| 622 | Cargo Networking | 找到 Cape Town 并读到简介，与原表会员号一致。 |
| 633 | Trade Ocean SA | WCA 结果指向 ELITE 的多处分公司，原表会员号对应 Cape Town；该详情有所在地，Profile 只有请查看官网的占位语。 |

公司名和 ID Number 两种表单也在独立 Chrome 中用实际网页验证了提交参数。以上为 5 家抽样，没有运行模型，也没有修改用户现有任务。

## WCA 搜索提交失败

| Excel 首行 | 公司 | 来源 | 原始记录 |
| ---: | --- | --- | --- |
| 74 | DGL INTERNATIONAL TRANSPORT SERVICES \| DGL International | JC,WCA | 需复核：JC DGL INTERNATIONAL TRANSPORT SERVICES \| DGL International：名录无结果；DGL INTERNATIONAL TRANSPORT：有候选，但无法确认是同一家公司；WCA DGL INTERNATIONAL TRANSPORT SERVICES \| DGL International：无法提交公司名搜索：尚未进入目标页面；DGL INTERNATIONAL TRANSPORT：未识别到候选或明确的无结果提示 |
| 194 | TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Logistics (Proprietary) Limited | JC,WCA | JC TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Logistics (Proprietary) Limited：名录无结果；TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Logistics (Proprietary：名录无结果；WCA TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Logistics (Proprietary) Limited：没有识别到公司列表区域；TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Logistics (Proprietary：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 195 | TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Project Logistics (Proprietary) Limited \| Tradestream Logistics (Proprietary) Limited | JC,WCA | JC TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Project Logistics (Proprietary) Limited \| Tradestream Logistics (Proprietary) Limited：名录无结果；TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Project Logistics (Proprietary) Limited \| Tradestream Logistics (Proprietary：名录无结果；WCA TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Project Logistics (Proprietary) Limited \| Tradestream Logistics (Proprietary) Limited：无法提交公司名搜索：页面已打开，未读到所需内容；TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Project Logistics (Proprietary) Limited \| Tr |
| 196 | Rangel Logistics South Africa (Pty) Ltd \| Rangel Logistics South Africa, Pty. Ltd. | JC,WCA | JC Rangel Logistics South Africa (Pty) Ltd \| Rangel Logistics South Africa, Pty. Ltd.：名录无结果；Rangel Logistics South Africa (Pty) Ltd \| Rangel Logistics South Africa, Pty：名录无结果；WCA Rangel Logistics South Africa (Pty) Ltd \| Rangel Logistics South Africa, Pty. Ltd.：无法提交公司名搜索：页面已打开，未读到所需内容；Rangel Logistics South Africa (Pty) Ltd \| Rangel Logistics South Africa, Pty：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 204 | Prime Logistic Solutions (Pty) Ltd \| Prime Logistic Solutions (Pty.) Ltd. | JC,WCA | JC Prime Logistic Solutions (Pty) Ltd \| Prime Logistic Solutions (Pty.) Ltd.：名录无结果；Prime Logistic Solutions (Pty) Ltd \| Prime Logistic Solutions (Pty：名录无结果；WCA Prime Logistic Solutions (Pty) Ltd \| Prime Logistic Solutions (Pty.) Ltd.：无法提交公司名搜索：页面已打开，未读到所需内容；Prime Logistic Solutions (Pty) Ltd \| Prime Logistic Solutions (Pty：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 205 | Forwarding African Transport Services (Pty) Ltd \| Forwarding African Transport Services | JC,WCA | 需复核：JC Forwarding African Transport Services (Pty) Ltd \| Forwarding African Transport Services：名录无结果；Forwarding African Transport：有候选，但无法确认是同一家公司；WCA Forwarding African Transport Services (Pty) Ltd \| Forwarding African Transport Services：无法提交公司名搜索：页面已打开，未读到所需内容；Forwarding African Transport：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 208 | DN Freight, The Trading Name Of Temoore Freight Agents CC \| DN Freight | JC,WCA | 需复核：JC DN Freight, The Trading Name Of Temoore Freight Agents CC \| DN Freight：名录无结果；DN Freight The：有候选，但无法确认是同一家公司；WCA DN Freight, The Trading Name Of Temoore Freight Agents CC \| DN Freight：无法提交公司名搜索：页面已打开，未读到所需内容；DN Freight The：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 216 | INTO AFRICA CLEARING & LOGISTICS (PTY) LTD \| Into Africa Clearing and Logistics (Pty.) Ltd. | JC,WCA | JC INTO AFRICA CLEARING & LOGISTICS (PTY) LTD \| Into Africa Clearing and Logistics (Pty.) Ltd.：名录无结果；INTO AFRICA CLEARING & LOGISTICS (PTY) LTD \| Into Africa Clearing and Logistics (Pty：名录无结果；WCA INTO AFRICA CLEARING & LOGISTICS (PTY) LTD \| Into Africa Clearing and Logistics (Pty.) Ltd.：无法提交公司名搜索：尚未进入目标页面；INTO AFRICA CLEARING & LOGISTICS (PTY) LTD \| Into Africa Clearing and Logistics (Pty：未识别到候选或明确的无结果提示 |
| 281 | Egyptian Global Logistics (EGL) | WCA | WCA Egyptian Global Logistics (EGL)：无法提交公司名搜索：页面已打开，未读到所需内容；Egyptian Global Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 288 | Egyptian House of Shipping , | WCA | WCA Egyptian House of Shipping ,：无法提交公司名搜索：页面已打开，未读到所需内容；Egyptian House of Shipping：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 291 | FAIRTRANS Marine Trading & Forwarding Co. , | WCA | WCA FAIRTRANS Marine Trading & Forwarding Co. ,：无法提交公司名搜索：页面已打开，未读到所需内容；FAIRTRANS Marine Trading & Forwarding Co：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 292 | First Global Logistics | WCA | WCA First Global Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 297 | LATT Logistics S.A.E | WCA | WCA LATT Logistics S.A.E：无法提交公司名搜索：页面已打开，未读到所需内容；LATT Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 300 | Marine & Engineering Services (Mesco) | WCA | WCA Marine & Engineering Services (Mesco)：无法提交公司名搜索：页面已打开，未读到所需内容；Marine Engineering Services：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 307 | Navigator Egypt | WCA | WCA Navigator Egypt：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 321 | Pyramids Freight Services (PFS) | WCA | WCA Pyramids Freight Services (PFS)：无法提交公司名搜索：页面已打开，未读到所需内容；Pyramids Freight Services：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 330 | Relan Global Logistic | WCA | WCA Relan Global Logistic：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 332 | Smart Logistics Solutions , | WCA | WCA Smart Logistics Solutions ,：无法提交公司名搜索：页面已打开，未读到所需内容；Smart Logistics Solutions：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 333 | World Freight Egypt , | WCA | WCA World Freight Egypt ,：无法提交公司名搜索：页面已打开，未读到所需内容；World Freight Egypt：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 334 | Advanced for Shipping and Logistics , | WCA | WCA Advanced for Shipping and Logistics ,：无法提交公司名搜索：页面已打开，未读到所需内容；Advanced for Shipping and Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 336 | Africa Logistics Corp. Egypt S.A.E. | WCA | WCA Africa Logistics Corp. Egypt S.A.E.：无法提交公司名搜索：页面已打开，未读到所需内容；Africa Logistics Corp. Egypt：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 342 | Al Badr Group | WCA | WCA Al Badr Group：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 345 | Al Hoda For Cargo And Clearance | WCA | WCA Al Hoda For Cargo And Clearance：无法提交公司名搜索：页面已打开，未读到所需内容；Al Hoda For：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 348 | ASMA MARINE | WCA | WCA ASMA MARINE：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 351 | Blue Sky Logistics | WCA | WCA Blue Sky Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 353 | Cairo Freight (Amgad Hassanien) | WCA | WCA Cairo Freight (Amgad Hassanien)：无法提交公司名搜索：页面已打开，未读到所需内容；Cairo Freight Amgad：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 355 | Cross Ocean For Logistics & Trading Co. | WCA | WCA Cross Ocean For Logistics & Trading Co.：无法提交公司名搜索：页面已打开，未读到所需内容；Cross Ocean For Logistics & Trading Co：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 361 | Delta Express | WCA | WCA Delta Express：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 366 | DGL International | WCA | WCA DGL International：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 376 | Earth Link Freight and Marketing Services , | WCA | WCA Earth Link Freight and Marketing Services ,：无法提交公司名搜索：页面已打开，未读到所需内容；Earth Link Freight and Marketing Services：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 379 | ECL Global Logistics Services , | WCA | WCA ECL Global Logistics Services ,：无法提交公司名搜索：页面已打开，未读到所需内容；ECL Global Logistics Services：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 381 | Egyptian International Shipping Agencies & Services | WCA | WCA Egyptian International Shipping Agencies & Services：无法提交公司名搜索：页面已打开，未读到所需内容；Egyptian International Shipping：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 388 | Elite Logistics Corporation | WCA | WCA Elite Logistics Corporation：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 390 | Freight Solutions Co. | WCA | WCA Freight Solutions Co.：无法提交公司名搜索：页面已打开，未读到所需内容；Freight Solutions Co：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 392 | Global Cargo System (G.C.S) | WCA | WCA Global Cargo System (G.C.S)：无法提交公司名搜索：页面已打开，未读到所需内容；Global Cargo System：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 394 | Horus Air & Sea Transport (HAST) | WCA | WCA Horus Air & Sea Transport (HAST)：无法提交公司名搜索：页面已打开，未读到所需内容；Horus Air Sea：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 402 | KDM Global Logistics , | WCA | WCA KDM Global Logistics ,：没有识别到公司列表区域；KDM Global Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 409 | Khedivial Marine Logistics S.A.E. | WCA | WCA Khedivial Marine Logistics S.A.E.：无法提交公司名搜索：页面已打开，未读到所需内容；Khedivial Marine Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 411 | Link Cargo , | WCA | WCA Link Cargo ,：无法提交公司名搜索：页面已打开，未读到所需内容；Link Cargo：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 416 | Master International Logistics | WCA | WCA Master International Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 420 | MGL Cargo Services L.L.C. , | WCA | WCA MGL Cargo Services L.L.C. ,：无法提交公司名搜索：页面已打开，未读到所需内容；MGL Cargo Services L.L.C：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 428 | Nile Logistics International | WCA | WCA Nile Logistics International：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 430 | Nile Valley Shipping , | WCA | WCA Nile Valley Shipping ,：无法提交公司名搜索：页面已打开，未读到所需内容；Nile Valley Shipping：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 431 | Ocean Air Logistics , | WCA | WCA Ocean Air Logistics ,：无法提交公司名搜索：页面已打开，未读到所需内容；Ocean Air Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 435 | Royal Logistics Services | WCA | WCA Royal Logistics Services：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 437 | Royal Med for Trading and Logistics Company | WCA | WCA Royal Med for Trading and Logistics Company：无法提交公司名搜索：页面已打开，未读到所需内容；Royal Med for：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 439 | Shashati Freight Service | WCA | WCA Shashati Freight Service：无法提交公司名搜索：页面尚未允许读取或正在导航 |
| 448 | Sky Express Co | WCA | WCA Sky Express Co：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 451 | Sun Express I.E.C. | WCA | WCA Sun Express I.E.C.：无法提交公司名搜索：页面已打开，未读到所需内容；Sun Express I.E.C：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 453 | Swift Logistics & Shipping International L.L.C. | WCA | WCA Swift Logistics & Shipping International L.L.C.：无法提交公司名搜索：页面已打开，未读到所需内容；Swift Logistics & Shipping International：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 461 | TFC Logistics , | WCA | WCA TFC Logistics ,：无法提交公司名搜索：页面已打开，未读到所需内容；TFC Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 466 | Tiffany Cargo Systems | WCA | WCA Tiffany Cargo Systems：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 468 | Trans Trade | WCA | WCA Trans Trade：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 471 | Vertex Express | WCA | WCA Vertex Express：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 473 | TEU , | WCA | WCA TEU ,：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 474 | Orbit Line Marine Service | WCA | WCA Orbit Line Marine Service：无法提交公司名搜索：页面已打开，未读到所需内容；Orbit Line Marine：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 485 | Pan Marine Logistics Services | WCA | WCA Pan Marine Logistics Services：无法提交公司名搜索：页面已打开，未读到所需内容；Pan Marine Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 488 | Egyptian & Emirates Air Cargo Services (L.L.C.) | WCA | WCA Egyptian & Emirates Air Cargo Services (L.L.C.)：无法提交公司名搜索：页面已打开，未读到所需内容；Egyptian & Emirates Air Cargo Services：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 494 | International Cargo Service , | WCA | WCA International Cargo Service ,：无法提交公司名搜索：页面已打开，未读到所需内容；International Cargo Service：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 496 | MYCS Egypt | WCA | WCA MYCS Egypt：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 499 | Nawlon Egypt - Subsidiary of First Global Logistics Group | WCA | WCA Nawlon Egypt - Subsidiary of First Global Logistics Group：无法提交公司名搜索：页面已打开，未读到所需内容；Nawlon Egypt Subsidiary：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 501 | Teconja Egypt | WCA | WCA Teconja Egypt：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 503 | SMSA Express LLC Egypt | WCA | WCA SMSA Express LLC Egypt：无法提交公司名搜索：页面已打开，未读到所需内容；SMSA Express LLC：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 505 | ESG Shipping & Logistics S.A.E | WCA | WCA ESG Shipping & Logistics S.A.E：无法提交公司名搜索：页面已打开，未读到所需内容；ESG Shipping & Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 514 | Falcon Freight Group S.A.E | WCA | WCA Falcon Freight Group S.A.E：没有识别到公司列表区域；Falcon Freight Group：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 516 | 3N Logistics LLC | WCA | WCA 3N Logistics LLC：无法提交公司名搜索：页面已打开，未读到所需内容；3N Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 519 | Dragon Express | WCA | WCA Dragon Express：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 520 | S L I For International Freight | WCA | WCA S L I For International Freight：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 522 | LAM Egypt for Shipping and Logistics | WCA | WCA LAM Egypt for Shipping and Logistics：无法提交公司名搜索：页面已打开，未读到所需内容；LAM Egypt for：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 524 | Logistics Plus Middle East | WCA | WCA Logistics Plus Middle East：无法提交公司名搜索：页面已打开，未读到所需内容；Logistics Plus Middle：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 526 | Servex Global Logistics Egypt | WCA | WCA Servex Global Logistics Egypt：无法提交公司名搜索：页面已打开，未读到所需内容；Servex Global Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 528 | ElKhalifa Cargo | WCA | WCA ElKhalifa Cargo：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 533 | Unimar Shipping Services Egypt Co | WCA | WCA Unimar Shipping Services Egypt Co：无法提交公司名搜索：页面已打开，未读到所需内容；Unimar Shipping Services：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 535 | El Bedaya Logistics | WCA | WCA El Bedaya Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 537 | Swift Logistic Solutions | WCA | WCA Swift Logistic Solutions：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 539 | Seagate Express for Shipping Agencies ESC | WCA | WCA Seagate Express for Shipping Agencies ESC：无法提交公司名搜索：页面已打开，未读到所需内容；Seagate Express for：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 541 | Waterways Logistics | WCA | WCA Waterways Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 543 | Egypt Logistics | WCA | WCA Egypt Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 545 | A.M Cargo for World Transportation | WCA | WCA A.M Cargo for World Transportation：无法提交公司名搜索：页面已打开，未读到所需内容；A M Cargo：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 548 | SeaFrigo Airfreight | WCA | WCA SeaFrigo Airfreight：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 550 | JANNA For Logistics Services | WCA | WCA JANNA For Logistics Services：无法提交公司名搜索：页面已打开，未读到所需内容；JANNA For Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 552 | Skyfer Logistic Inc. | WCA | WCA Skyfer Logistic Inc.：无法提交公司名搜索：页面已打开，未读到所需内容；Skyfer Logistic：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 555 | Core Logistics | WCA | WCA Core Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 557 | MA Anderson for Warehouse Management | WCA | WCA MA Anderson for Warehouse Management：无法提交公司名搜索：页面已打开，未读到所需内容；MA Anderson for：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 559 | Brothers Group | WCA | WCA Brothers Group：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 561 | Perfect Logistics | WCA | WCA Perfect Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 562 | C. Steinweg Egypt L.L.C | WCA | WCA C. Steinweg Egypt L.L.C：无法提交公司名搜索：页面已打开，未读到所需内容；C. Steinweg Egypt：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 563 | SMASH Global Logistics | WCA | WCA SMASH Global Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 565 | Egy Logistics Co. | WCA | WCA Egy Logistics Co.：无法提交公司名搜索：页面已打开，未读到所需内容；Egy Logistics Co：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 568 | International Logistics Solutions L.L.C | WCA | WCA International Logistics Solutions L.L.C：无法提交公司名搜索：页面已打开，未读到所需内容；International Logistics Solutions：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 572 | Celia Shipping and Logistics Services SAE | WCA | WCA Celia Shipping and Logistics Services SAE：无法提交公司名搜索：页面已打开，未读到所需内容；Celia Shipping and Logistics Services：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 575 | K&S Global Logistics Co. | WCA | WCA K&S Global Logistics Co.：无法提交公司名搜索：页面已打开，未读到所需内容；K&S Global Logistics Co：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 581 | Cairo International Logistics Co. | WCA | WCA Cairo International Logistics Co.：无法提交公司名搜索：页面已打开，未读到所需内容；Cairo International Logistics Co：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 593 | Transco S.A. | WCA | WCA Transco S.A.：无法提交公司名搜索：页面已打开，未读到所需内容；Transco S.A：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 597 | Videri Enterprise | WCA | WCA Videri Enterprise：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 599 | Westports Sarlu \| Westports Logistics | JC,WCA | JC Westports Sarlu \| Westports Logistics：名录无结果；Westports Sarlu Westports：名录无结果；WCA Westports Sarlu \| Westports Logistics：无法提交公司名搜索：页面已打开，未读到所需内容；Westports Sarlu Westports：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 600 | Westports Sarlu | WCA | WCA Westports Sarlu：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 602 | Holy Price Logistics Worldwide Sarlu. | WCA | WCA Holy Price Logistics Worldwide Sarlu.：无法提交公司名搜索：页面已打开，未读到所需内容；Holy Price Logistics Worldwide Sarlu：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 603 | OMR Transit Sarl | WCA | WCA OMR Transit Sarl：无法提交公司名搜索：页面已打开，未读到所需内容；OMR Transit：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 605 | Dickson's 2H Sarl. | WCA | WCA Dickson's 2H Sarl.：无法提交公司名搜索：页面已打开，未读到所需内容；Dickson's 2H：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 607 | TOP-INGENTRACT SARL | WCA | WCA TOP-INGENTRACT SARL：无法提交公司名搜索：页面已打开，未读到所需内容；TOP-INGENTRACT：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 609 | AS Logistics Sarl \| AS-Logistics Niger Sarl | WCA | WCA AS Logistics Sarl \| AS-Logistics Niger Sarl：无法提交公司名搜索：页面已打开，未读到所需内容；AS Logistics Sarl \| AS-Logistics Niger：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 610 | Fortune Global Shipping & Logistics Limited | WCA | WCA Fortune Global Shipping & Logistics Limited：无法提交公司名搜索：页面已打开，未读到所需内容；Fortune Global Shipping & Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 611 | Fortune Global Shipping & Logistics Limited \| Fortune Global Shipping and Logistics Limited | JC,WCA | JC Fortune Global Shipping & Logistics Limited \| Fortune Global Shipping and Logistics Limited：名录无结果；Fortune Global Shipping & Logistics Limited \| Fortune Global Shipping and Logistics：名录无结果；WCA Fortune Global Shipping & Logistics Limited \| Fortune Global Shipping and Logistics Limited：无法提交公司名搜索：页面已打开，未读到所需内容；Fortune Global Shipping & Logistics Limited \| Fortune Global Shipping and Logistics：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 612 | Priority Worldwide | JC,WCA | 需复核：JC Priority Worldwide：有候选，但无法确认是同一家公司；会员号 105535：名录无结果；会员号 120992：名录无结果；WCA Priority Worldwide：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 614 | Supermaritime Benin SA | WCA | WCA Supermaritime Benin SA：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 616 | 1UP CARGO SOUTH AFRICA PTY. LTD. | WCA | WCA 1UP CARGO SOUTH AFRICA PTY. LTD.：无法提交公司名搜索：页面已打开，未读到所需内容；1UP CARGO SOUTH AFRICA PTY：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 617 | African Logistics & Shipping SA (Pty.) Ltd. | WCA | WCA African Logistics & Shipping SA (Pty.) Ltd.：无法提交公司名搜索：页面已打开，未读到所需内容；African Logistics & Shipping SA (Pty：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 622 | Cargo Networking | WCA | WCA Cargo Networking：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 623 | Federal Clearing & Forwarding Co. Pty. Ltd. | WCA | WCA Federal Clearing & Forwarding Co. Pty. Ltd.：无法提交公司名搜索：页面已打开，未读到所需内容；Federal Clearing & Forwarding Co. Pty：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 625 | JETAM Foreign Trade & Logistics | WCA | WCA JETAM Foreign Trade & Logistics：无法提交公司名搜索：页面已打开，未读到所需内容；JETAM Foreign Trade：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 627 | Prime Logistic Solutions (Pty.) Ltd. | WCA | WCA Prime Logistic Solutions (Pty.) Ltd.：无法提交公司名搜索：页面已打开，未读到所需内容；Prime Logistic Solutions (Pty：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 628 | Stacks Logistics (Pty.) Ltd. | WCA | WCA Stacks Logistics (Pty.) Ltd.：无法提交公司名搜索：页面已打开，未读到所需内容；Stacks Logistics (Pty：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 633 | Trade Ocean SA | WCA | WCA Trade Ocean SA：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 636 | CPR Freight Management cc | WCA | WCA CPR Freight Management cc：无法提交公司名搜索：页面已打开，未读到所需内容；CPR Freight Management：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 638 | Legit International Freight | WCA | WCA Legit International Freight：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 640 | Logistic Management Services | WCA | WCA Logistic Management Services：无法提交公司名搜索：尚未进入目标页面 |
| 643 | Oriental Shipping | WCA | WCA Oriental Shipping：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 645 | Paccon Logistics SA (Pty) Ltd | WCA | WCA Paccon Logistics SA (Pty) Ltd：无法提交公司名搜索：页面已打开，未读到所需内容；Paccon Logistics SA (Pty：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 648 | Seamaster Maritime & Logistics (Pty.) Ltd. | WCA | WCA Seamaster Maritime & Logistics (Pty.) Ltd.：无法提交公司名搜索：页面已打开，未读到所需内容；Seamaster Maritime & Logistics (Pty：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 649 | Skywaves Global Forwarding | WCA | WCA Skywaves Global Forwarding：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 651 | Sozo Logistics (Pty) Ltd | WCA | WCA Sozo Logistics (Pty) Ltd：无法提交公司名搜索：页面已打开，未读到所需内容；Sozo Logistics (Pty：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 653 | SRP SHIPPING Pty Ltd | WCA | WCA SRP SHIPPING Pty Ltd：无法提交公司名搜索：页面已打开，未读到所需内容；SRP SHIPPING Pty：无法提交公司名搜索：页面已打开，未读到所需内容 |
| 656 | Stella Shipping (a division of Alpha Shipping) | WCA | WCA Stella Shipping (a division of Alpha Shipping)：无法提交公司名搜索：页面已打开，未读到所需内容；Stella Shipping a：无法提交公司名搜索：页面已打开，未读到所需内容 |

## 结果列表不明确

| Excel 首行 | 公司 | 来源 | 原始记录 |
| ---: | --- | --- | --- |
| 42 | TEU Co \| TEU | JC,WCA | JC TEU Co \| TEU：名录无结果；WCA TEU Co \| TEU：未识别到候选或明确的无结果提示 |
| 93 | Cross Ocean For Logistics & Trading \| Cross Ocean For Logistics & Trading Co. | JC,WCA | JC Cross Ocean For Logistics & Trading \| Cross Ocean For Logistics & Trading Co.：名录无结果；Cross Ocean For Logistics & Trading \| Cross Ocean For Logistics & Trading Co：名录无结果；WCA Cross Ocean For Logistics & Trading \| Cross Ocean For Logistics & Trading Co.：未识别到候选或明确的无结果提示；Cross Ocean For Logistics & Trading \| Cross Ocean For Logistics & Trading Co：未识别到候选或明确的无结果提示 |
| 192 | ALPHA SHIPPING AGENCY (PTY) LTD \| Stella Shipping (a division of Alpha Shipping) | JC,WCA | 需复核：JC ALPHA SHIPPING AGENCY (PTY) LTD \| Stella Shipping (a division of Alpha Shipping)：名录无结果；ALPHA SHIPPING AGENCY：有候选，但无法确认是同一家公司；WCA ALPHA SHIPPING AGENCY (PTY) LTD \| Stella Shipping (a division of Alpha Shipping)：未识别到候选或明确的无结果提示；ALPHA SHIPPING AGENCY：返回了其他公司 |
| 193 | TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Logistics (Proprietary) Limited \| Tradestream Project Logistics (Proprietary) Limited | JC,WCA | JC TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Logistics (Proprietary) Limited \| Tradestream Project Logistics (Proprietary) Limited：名录无结果；TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Logistics (Proprietary) Limited \| Tradestream Project Logistics (Proprietary：名录无结果；WCA TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Logistics (Proprietary) Limited \| Tradestream Project Logistics (Proprietary) Limited：未识别到候选或明确的无结果提示；TRADESTREAM LOGISTICS (PTY) LTD \| Tradestream Logistics (Proprietary) Limited \| Tradestream Projec |
| 226 | SPECIALISED INTERNATIONAL FREIGHT (PTY) LTD \| Specialised International Freight (Pty.) Ltd \| Specialised International Freight (Pty.) Ltd. | JC,WCA | JC SPECIALISED INTERNATIONAL FREIGHT (PTY) LTD \| Specialised International Freight (Pty.) Ltd \| Specialised International Freight (Pty.) Ltd.：名录无结果；SPECIALISED INTERNATIONAL FREIGHT (PTY) LTD \| Specialised International Freight (Pty.) Ltd \| Specialised International Freight (Pty：名录无结果；WCA SPECIALISED INTERNATIONAL FREIGHT (PTY) LTD \| Specialised International Freight (Pty.) Ltd \| Specialised International Freight (Pty.) Ltd.：未识别到候选或明确的无结果提示；SPECIALISED INTERNATIONAL FREIGHT (PTY) LTD \| Specialised International Fre |
| 233 | RANGEL LOGISTICS TANZANIA LIMITED \| Rangel Logistics Tanzania, Ltd. | JC,WCA | JC RANGEL LOGISTICS TANZANIA LIMITED \| Rangel Logistics Tanzania, Ltd.：名录无结果；RANGEL LOGISTICS TANZANIA LIMITED \| Rangel Logistics Tanzania：名录无结果；WCA RANGEL LOGISTICS TANZANIA LIMITED \| Rangel Logistics Tanzania, Ltd.：未识别到候选或明确的无结果提示；RANGEL LOGISTICS TANZANIA LIMITED \| Rangel Logistics Tanzania：未识别到候选或明确的无结果提示 |
| 240 | Linear East Africa Agency Co. Limited \| Linear East Africa Agency Ltd | JC,WCA | JC Linear East Africa Agency Co. Limited \| Linear East Africa Agency Ltd：名录无结果；Linear East Africa Agency Co. Limited \| Linear East Africa Agency：名录无结果；WCA Linear East Africa Agency Co. Limited \| Linear East Africa Agency Ltd：未识别到候选或明确的无结果提示；Linear East Africa Agency Co. Limited \| Linear East Africa Agency：未识别到候选或明确的无结果提示 |
| 267 | LINEAR EAST AFRICA AGENCY LIMITED \| Linear East Africa Agency Ltd. | JC,WCA | JC LINEAR EAST AFRICA AGENCY LIMITED \| Linear East Africa Agency Ltd.：名录无结果；LINEAR EAST AFRICA AGENCY LIMITED \| Linear East Africa Agency：名录无结果；WCA LINEAR EAST AFRICA AGENCY LIMITED \| Linear East Africa Agency Ltd.：未识别到候选或明确的无结果提示；LINEAR EAST AFRICA AGENCY LIMITED \| Linear East Africa Agency：未识别到候选或明确的无结果提示 |
| 271 | ASL MADAGASCAR \| SOCIETE AIR SEA LOGISTICS(ASL) , | JC,WCA | JC ASL MADAGASCAR \| SOCIETE AIR SEA LOGISTICS(ASL) ,：名录无结果；ASL MADAGASCAR \| SOCIETE AIR SEA LOGISTICS(ASL)：名录无结果；WCA ASL MADAGASCAR \| SOCIETE AIR SEA LOGISTICS(ASL) ,：未识别到候选或明确的无结果提示；ASL MADAGASCAR \| SOCIETE AIR SEA LOGISTICS(ASL)：未识别到候选或明确的无结果提示 |
| 277 | Blue Line Egypt For Logistics Services & Trading , | WCA | WCA Blue Line Egypt For Logistics Services & Trading ,：未识别到候选或明确的无结果提示；Blue Line Egypt For Logistics Services & Trading：未识别到候选或明确的无结果提示 |
| 395 | Inter Freight Cargo System | WCA | WCA Inter Freight Cargo System：未识别到候选或明确的无结果提示；Inter Freight Cargo：未识别到候选或明确的无结果提示 |
| 398 | JIT International Logistics , | WCA | WCA JIT International Logistics ,：未识别到候选或明确的无结果提示；JIT International Logistics：未识别到候选或明确的无结果提示 |
| 509 | Challenge Logistics Group | WCA | WCA Challenge Logistics Group：未识别到候选或明确的无结果提示 |

## 候选身份未确认

| Excel 首行 | 公司 | 来源 | 原始记录 |
| ---: | --- | --- | --- |
| 23 | Fast Forward Logistics | JC,WCA | 需复核：未能读取搜索页面。请检查网络或直接补录页面资料。；WCA Fast Forward Logistics：有候选，但无法确认是同一家公司 |
| 47 | AT Logistics | JC,WCA | 需复核：JC AT Logistics：有候选，但无法确认是同一家公司；WCA AT Logistics：有候选，但无法确认是同一家公司 |
| 136 | remier Trans Services for Shipping & Clearance | JC | JC remier Trans Services for Shipping & Clearance：返回了其他公司；remier Trans Services：返回了其他公司；会员号 156662：有候选，但无法确认是同一家公司 |
| 238 | BRIDGEWAY SHIPPING & CLEARING SERVICES (L.L.C) | JC,WCA | 需复核：JC BRIDGEWAY SHIPPING & CLEARING SERVICES (L.L.C)：有候选，但无法确认是同一家公司；BRIDGEWAY SHIPPING & CLEARING SERVICES：有候选，但无法确认是同一家公司；会员号 156306：名录无结果；WCA BRIDGEWAY SHIPPING & CLEARING SERVICES (L.L.C)：有候选，但无法确认是同一家公司；BRIDGEWAY SHIPPING & CLEARING SERVICES：有候选，但无法确认是同一家公司 |
| 276 | Air Ocean Line | WCA | WCA Air Ocean Line：有候选，但无法确认是同一家公司 |
| 513 | WWL Egypt Logistics Limited | WCA | WCA WWL Egypt Logistics Limited：有候选，但无法确认是同一家公司；WWL Egypt Logistics：有候选，但无法确认是同一家公司 |

## JC 公司风险提示

| Excel 首行 | 公司 | 来源 | 原始记录 |
| ---: | --- | --- | --- |
| 5 | SAFE TRANS | JC | 公司风险提示：JCtrans 标记此公司有风险，需单独核对。 |
| 46 | ADVANCED LOGISTIC | JC | 公司风险提示：JCtrans 将本次查询转到公司风险提示页；这家公司需单独核对。 |
| 68 | Pack 'N' Move Logistics Egypt | JC | 公司风险提示：JCtrans 标记此公司有风险，需单独核对。 |

## 未查到（单列）

| Excel 首行 | 公司 | 来源 | 原始记录 |
| ---: | --- | --- | --- |
| 223 | EYOND FREIGHT SOLUTIONS (PTY) LTD | JC | JC EYOND FREIGHT SOLUTIONS (PTY) LTD：返回了其他公司；EYOND FREIGHT SOLUTIONS (PTY：返回了其他公司 |
| 511 | Confreight | WCA | WCA Confreight：返回了其他公司 |
| 587 | TEU | WCA | WCA TEU：返回了其他公司 |
