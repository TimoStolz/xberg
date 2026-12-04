# `type1_glyphs.pdf`: formulas recognised by the built-in `latex_ocr` model (xberg 1.5.5)
Same config (`pp_doc_layout_v3`, `formula_model='latex_ocr'`), same model, same page. Only the page raster differs: native renderer (`xberg-native-pdf`) vs. pdfium (`XBERG_RASTER_PDFIUM=1`, experiment patch).

## type1_glyphs.pdf, native raster (arm X3, 7.39 s)
Text layer (identical in both arms):
```
# Expected value and variance

Let X be a discrete random variable with values x and probabilities $P(X = x)$. The expected value is the sum over all values x weighted by their probability, and the variance measures the spread around the expected value. Both are written with the letters x, n and the capital Greek letter Sigma; none of them is a Xi, a xi or a nu. X E[X] = x P(X = x),

$$
\operatorn ...
```
`document.formulas` (6 entries):
```
(1)
(2)
\Phi(\zeta)=\mathrm{~\frac{~\sqrt{\displaystyle\hat{\Sigma}}~}{\hat{\bf2}\hat{\Pi}}~}\hat{\epsilon}\hat{\bar{\Sigma}}~-\frac{~(\hat{\zeta}-\propto\hat{\bf\Delta}^{2}~}{\bf\Omega}^{2}~~~.
({\mathcal{3}})
\operatorname{E}\left[\Xi^{}\right]={\begin{array}{l}{4}\\ {\varsigma}\end{array}}\xi^{}\operatorname{II}(\Xi\ =\left.\zeta_{1}^{}\right.\qquad\varsigma\circ\Phi(\Xi\ )={\textrm{E}}(\Xi\ -\mathrm{E}\left[\Xi\right.\right])\ .
\begin{array}{c c}{{\zeta=~\displaystyle\frac{1}{\nabla}{{}}{}\!\!\!\begin{array}{c}{{\bar{\Sigma}^{\vee}}}\\ {{}}&{{}}\\ {{}}&{{1=1}}\end{array}\zeta_{1},\qquad\bar{\Omega}^{2}=~{\frac{1}{\vee-1}}{{}\!\!\!\begin{array}{c}{{\bar{\Xi}}^{\vee}}\\ {{1=1}}&{{1=1}}\end{array}}^{{}}{(\zeta_{1}-\bar{\zeta})}^{2}.
```

## type1_glyphs.pdf, pdfium raster (arm X3p, 3.26 s)
Text layer (identical in both arms):
```
# Expected value and variance

Let X be a discrete random variable with values x and probabilities $P(X = x)$. The expected value is the sum over all values x weighted by their probability, and the variance measures the spread around the expected value. Both are written with the letters x, n and the capital Greek letter Sigma; none of them is a Xi, a xi or a nu. X E[X] = x P(X = x),

$$
E[X]=\sum_ ...
```
`document.formulas` (6 entries):
```
(1)
\left(2\right)
f(x)=\frac{1}{\sigma\sqrt{2\pi}}\exp\biggl(-\frac{(x-\mu)^{2}}{2\sigma^{2}}\biggr)\,.
\left(3\right)
E[X]=\sum_{x}x\,P(X=x),\qquad\operatorname{Var}(X)=E\left[(X-E[X])^{2}\right]
\bar{x}=\frac{1}{n}\sum_{i=1}^{n}x_{i},\qquad s^{2}=\frac{1}{n-1}\sum_{i=1}^{n}(x_{i}-\bar{x})^{2}.
```

## type1_glyphs_no_tounicode.pdf, native raster (arm X3, 7.49 s)
Text layer (identical in both arms):
```
# Expected value and variance

Let X be a discrete random variable with values x and probabilities $P(X = x)$. The expected value is the sum over all values x weighted by their probability, and the variance measures the spread around the expected value. Both are written with the letters x, n and the capital Greek letter Sigma; none of them is a Xi, a xi or a nu. X E[X] = x P(X = x),

$$
\operatorn ...
```
`document.formulas` (6 entries):
```
(1)
(2)
\Phi(\zeta)=\mathrm{~\frac{~\sqrt{\displaystyle\hat{\Sigma}}~}{\hat{\bf2}\hat{\Pi}}~}\hat{\epsilon}\hat{\bar{\Sigma}}~-\frac{~(\hat{\zeta}-\propto\hat{\bf\Delta}^{2}~}{\bf\Omega}^{2}~~~.
({\mathcal{3}})
\operatorname{E}\left[\Xi^{}\right]={\begin{array}{l}{4}\\ {\varsigma}\end{array}}\xi^{}\operatorname{II}(\Xi\ =\left.\zeta_{1}^{}\right.\qquad\varsigma\circ\Phi(\Xi\ )={\textrm{E}}(\Xi\ -\mathrm{E}\left[\Xi\right.\right])\ .
\begin{array}{c c}{{\zeta=~\displaystyle\frac{1}{\nabla}{{}}{}\!\!\!\begin{array}{c}{{\bar{\Sigma}^{\vee}}}\\ {{}}&{{}}\\ {{}}&{{1=1}}\end{array}\zeta_{1},\qquad\bar{\Omega}^{2}=~{\frac{1}{\vee-1}}{{}\!\!\!\begin{array}{c}{{\bar{\Xi}}^{\vee}}\\ {{1=1}}&{{1=1}}\end{array}}^{{}}{(\zeta_{1}-\bar{\zeta})}^{2}.
```

## type1_glyphs_no_tounicode.pdf, pdfium raster (arm X3p, 3.56 s)
Text layer (identical in both arms):
```
# Expected value and variance

Let X be a discrete random variable with values x and probabilities $P(X = x)$. The expected value is the sum over all values x weighted by their probability, and the variance measures the spread around the expected value. Both are written with the letters x, n and the capital Greek letter Sigma; none of them is a Xi, a xi or a nu. X E[X] = x P(X = x),

$$
E[X]=\sum_ ...
```
`document.formulas` (6 entries):
```
(1)
\left(2\right)
f(x)=\frac{1}{\sigma\sqrt{2\pi}}\exp\biggl(-\frac{(x-\mu)^{2}}{2\sigma^{2}}\biggr)\,.
\left(3\right)
E[X]=\sum_{x}x\,P(X=x),\qquad\operatorname{Var}(X)=E\left[(X-E[X])^{2}\right]
\bar{x}=\frac{1}{n}\sum_{i=1}^{n}x_{i},\qquad s^{2}=\frac{1}{n-1}\sum_{i=1}^{n}(x_{i}-\bar{x})^{2}.
```

## Expected (LaTeX source of the three display equations, `type1_glyphs.tex`)
```
E[X]=\sum_{x} x\,P(X=x), \qquad \operatorname{Var}(X)=E\left[(X-E[X])^2\right]
\bar{x}=\frac{1}{n}\sum_{i=1}^{n} x_i, \qquad s^2=\frac{1}{n-1}\sum_{i=1}^{n}(x_i-\bar{x})^2 .
f(x)=\frac{1}{\sigma\sqrt{2\pi}}\exp\biggl(-\frac{(x-\mu)^2}{2\sigma^2}\biggr) .
```
